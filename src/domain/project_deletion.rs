use crate::domain::{
    COMPOSE_PROJECT_LABEL, ComposeProjectName, ConnectionGeneration, ContainerId, ContainerState,
    ContainerSummary, GatewayError, Labels, NetworkId, NetworkSummary, ResourceFreshness,
};
use std::{
    collections::BTreeSet,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT_PLAN_SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConfirmedContainerTarget {
    pub container_id: ContainerId,
    pub display_name: String,
    pub state_at_confirmation: ContainerState,
    pub labels_at_confirmation: Labels,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConfirmedNetworkTarget {
    pub network_id: NetworkId,
    pub display_name: String,
    pub labels_at_confirmation: Labels,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComposeProjectDeletionPlan {
    pub plan_id: String,
    pub project_key: ComposeProjectName,
    pub connection_generation: ConnectionGeneration,
    pub inventory_captured_at: SystemTime,
    pub containers: Vec<ConfirmedContainerTarget>,
    pub networks: Vec<ConfirmedNetworkTarget>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeletionPhase {
    Refresh,
    StopContainers,
    RevalidateMembership,
    RemoveContainers,
    VerifyContainersAbsent,
    RemoveNetworks,
    Complete,
}

impl DeletionPhase {
    pub fn display(self) -> &'static str {
        match self {
            Self::Refresh => "refreshing inventory",
            Self::StopContainers => "stopping containers",
            Self::RevalidateMembership => "revalidating project membership",
            Self::RemoveContainers => "removing containers",
            Self::VerifyContainersAbsent => "verifying containers are absent",
            Self::RemoveNetworks => "removing Compose networks",
            Self::Complete => "complete",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeletionResourceKind {
    Container,
    Network,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeletionOutcome {
    Succeeded,
    AlreadyAbsent,
    Skipped,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeletionTargetResult {
    pub phase: DeletionPhase,
    pub resource_kind: DeletionResourceKind,
    pub resource_id: String,
    pub display_name: String,
    pub outcome: DeletionOutcome,
    pub error: Option<GatewayError>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectDeletionOverall {
    Succeeded,
    CompletedWithErrors,
    Cancelled,
    ReconciliationRequired,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectDeletionResult {
    pub plan: ComposeProjectDeletionPlan,
    pub current_phase: DeletionPhase,
    pub target_results: Vec<DeletionTargetResult>,
    pub overall: ProjectDeletionOverall,
    pub remaining_retry_targets: Vec<ConfirmedNetworkTarget>,
    pub summary: String,
}

impl ProjectDeletionResult {
    pub fn unavailable(plan: ComposeProjectDeletionPlan, error: &GatewayError) -> Self {
        Self {
            plan,
            current_phase: DeletionPhase::Refresh,
            target_results: Vec::new(),
            overall: ProjectDeletionOverall::CompletedWithErrors,
            remaining_retry_targets: Vec::new(),
            summary: error.safe_message.to_string(),
        }
    }
}

/// Builds an exact immutable deletion plan from one fresh inventory generation.
///
/// # Errors
///
/// Returns an error when either required inventory category is not fresh.
pub fn build_deletion_plan(
    project_key: ComposeProjectName,
    generation: ConnectionGeneration,
    captured_at: SystemTime,
    containers: &[ContainerSummary],
    container_freshness: ResourceFreshness,
    networks: &[NetworkSummary],
    network_freshness: ResourceFreshness,
) -> Result<ComposeProjectDeletionPlan, GatewayError> {
    if !matches!(container_freshness, ResourceFreshness::Fresh)
        || !matches!(network_freshness, ResourceFreshness::Fresh)
    {
        return Err(GatewayError::new(
            crate::domain::GatewayErrorKind::DaemonUnavailable,
            "A current container and network inventory is required before deleting a project.",
        ));
    }

    let mut confirmed_containers: Vec<_> = containers
        .iter()
        .filter(|container| belongs_to_project(&container.labels, &project_key))
        .map(|container| ConfirmedContainerTarget {
            container_id: container.id.clone(),
            display_name: container_display_name(container),
            state_at_confirmation: container.state.clone(),
            labels_at_confirmation: container.labels.clone(),
        })
        .collect();
    confirmed_containers.sort_by(|left, right| left.container_id.cmp(&right.container_id));

    let mut confirmed_networks: Vec<_> = networks
        .iter()
        .filter(|network| belongs_to_project(&network.labels, &project_key))
        .map(|network| ConfirmedNetworkTarget {
            network_id: network.id.clone(),
            display_name: network.name.clone(),
            labels_at_confirmation: network.labels.clone(),
        })
        .collect();
    confirmed_networks.sort_by(|left, right| left.network_id.cmp(&right.network_id));

    let timestamp = captured_at
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let sequence = NEXT_PLAN_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    Ok(ComposeProjectDeletionPlan {
        plan_id: format!("pd-{}-{timestamp}-{sequence}", generation.0),
        project_key,
        connection_generation: generation,
        inventory_captured_at: captured_at,
        containers: confirmed_containers,
        networks: confirmed_networks,
    })
}

pub fn belongs_to_project(labels: &Labels, project_key: &ComposeProjectName) -> bool {
    labels
        .get(COMPOSE_PROJECT_LABEL)
        .is_some_and(|value| !value.is_empty() && value == project_key.as_str())
}

pub fn project_member_ids(
    containers: &[ContainerSummary],
    project_key: &ComposeProjectName,
) -> BTreeSet<ContainerId> {
    containers
        .iter()
        .filter(|container| belongs_to_project(&container.labels, project_key))
        .map(|container| container.id.clone())
        .collect()
}

pub fn container_requires_stop(state: &ContainerState) -> bool {
    matches!(
        state,
        ContainerState::Running | ContainerState::Paused | ContainerState::Restarting
    )
}

fn container_display_name(container: &ContainerSummary) -> String {
    container
        .names
        .first()
        .cloned()
        .unwrap_or_else(|| container.id.display_short().to_owned())
}

#[cfg(test)]
mod tests {
    use super::{build_deletion_plan, container_requires_stop};
    use crate::domain::{
        COMPOSE_PROJECT_LABEL, ComposeProjectName, ConnectionGeneration, ContainerId,
        ContainerState, ContainerSummary, NetworkId, NetworkSummary, ResourceFreshness,
    };
    use std::{collections::BTreeMap, time::SystemTime};

    fn container(id: &str, project: Option<&str>) -> ContainerSummary {
        let mut labels = BTreeMap::new();
        if let Some(project) = project {
            labels.insert(COMPOSE_PROJECT_LABEL.to_owned(), project.to_owned());
        }
        ContainerSummary {
            id: ContainerId::new(id).expect("test ID"),
            names: vec![format!("/{id}")],
            image_reference: None,
            image_id: None,
            created_at: None,
            state: ContainerState::Running,
            status: None,
            health: None,
            ports: Vec::new(),
            mounts: Vec::new(),
            networks: Vec::new(),
            labels,
        }
    }

    fn network(id: &str, project: Option<&str>) -> NetworkSummary {
        let mut labels = BTreeMap::new();
        if let Some(project) = project {
            labels.insert(COMPOSE_PROJECT_LABEL.to_owned(), project.to_owned());
        }
        NetworkSummary {
            id: NetworkId::new(id).expect("test ID"),
            name: id.to_owned(),
            driver: None,
            scope: None,
            internal: Some(false),
            attachable: Some(false),
            ingress: Some(false),
            labels,
            ranges: vec![],
            endpoints: Some(
                [(
                    "foreign-endpoint".to_owned(),
                    crate::domain::NetworkEndpoint::default(),
                )]
                .into(),
            ),
        }
    }

    #[test]
    fn plan_selects_exactly_labelled_resources_not_attachment_only_networks() {
        let plan = build_deletion_plan(
            ComposeProjectName::new("demo").expect("project"),
            ConnectionGeneration(7),
            SystemTime::now(),
            &[
                container("member", Some("demo")),
                container("other", Some("demonstration")),
            ],
            ResourceFreshness::Fresh,
            &[
                network("project-network", Some("demo")),
                network("external", None),
            ],
            ResourceFreshness::Fresh,
        )
        .expect("fresh plan");

        assert_eq!(plan.containers.len(), 1);
        assert_eq!(plan.containers[0].container_id.as_str(), "member");
        assert_eq!(plan.networks.len(), 1);
        assert_eq!(plan.networks[0].network_id.as_str(), "project-network");
    }

    #[test]
    fn plan_requires_fresh_container_and_network_inventory() {
        let result = build_deletion_plan(
            ComposeProjectName::new("demo").expect("project"),
            ConnectionGeneration(1),
            SystemTime::now(),
            &[],
            ResourceFreshness::Fresh,
            &[],
            ResourceFreshness::Stale,
        );
        assert!(result.is_err());
    }

    #[test]
    fn only_active_states_require_a_graceful_stop() {
        assert!(container_requires_stop(&ContainerState::Running));
        assert!(container_requires_stop(&ContainerState::Paused));
        assert!(!container_requires_stop(&ContainerState::Exited));
    }
}
