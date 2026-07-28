use crate::domain::{ContainerId, ContainerState, ContainerSummary, ResourceFreshness};
use std::{cmp::Ordering, collections::BTreeMap};

pub const COMPOSE_PROJECT_LABEL: &str = "com.docker.compose.project";
pub const COMPOSE_SERVICE_LABEL: &str = "com.docker.compose.service";
pub const UNKNOWN_SERVICE: &str = "Unknown service";

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ComposeProjectName(String);

impl ComposeProjectName {
    pub fn new(value: impl Into<String>) -> Option<Self> {
        let value = value.into();
        (!value.trim().is_empty()).then_some(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ComposeServiceName(String);

impl ComposeServiceName {
    pub fn from_label(value: Option<&str>) -> Self {
        match value.filter(|value| !value.trim().is_empty()) {
            Some(value) => Self(value.to_owned()),
            None => Self(UNKNOWN_SERVICE.to_owned()),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum WorkloadKey {
    ComposeProject(ComposeProjectName),
    Standalone,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GroupState {
    Running,
    Stopped,
    Mixed,
    Transitioning,
    Unavailable,
}

impl GroupState {
    pub fn display(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Stopped => "Stopped",
            Self::Mixed => "Mixed",
            Self::Transitioning => "Transitioning",
            Self::Unavailable => "Unavailable",
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ContainerActionEligibility {
    pub can_start: bool,
    pub can_stop: bool,
    pub can_remove: bool,
    pub reason: Option<&'static str>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GroupActionEligibility {
    pub start_targets: Vec<ContainerId>,
    pub stop_targets: Vec<ContainerId>,
    pub reason: Option<&'static str>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContainerWorkload {
    pub container: ContainerSummary,
    pub service: ComposeServiceName,
    pub eligibility: ContainerActionEligibility,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComposeProjectGroup {
    pub key: ComposeProjectName,
    pub members: Vec<ContainerWorkload>,
    pub service_counts: BTreeMap<ComposeServiceName, usize>,
    pub running_count: usize,
    pub stopped_count: usize,
    pub unhealthy_count: usize,
    pub transitioning_count: usize,
    pub state: GroupState,
    pub eligibility: GroupActionEligibility,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkloadTree {
    pub projects: Vec<ComposeProjectGroup>,
    pub standalone: Vec<ContainerWorkload>,
    pub actions_available: bool,
}

pub fn actions_available(freshness: ResourceFreshness, connected: bool) -> bool {
    connected && matches!(freshness, ResourceFreshness::Fresh)
}

pub fn classify_workloads(
    containers: &[ContainerSummary],
    actions_are_available: bool,
) -> WorkloadTree {
    let mut projects = BTreeMap::<ComposeProjectName, Vec<ContainerWorkload>>::new();
    let mut standalone = Vec::new();

    for container in containers {
        let service = ComposeServiceName::from_label(
            container
                .labels
                .get(COMPOSE_SERVICE_LABEL)
                .map(String::as_str),
        );
        let member = ContainerWorkload {
            container: container.clone(),
            service,
            eligibility: container_eligibility(container, actions_are_available),
        };
        match container
            .labels
            .get(COMPOSE_PROJECT_LABEL)
            .and_then(|value| ComposeProjectName::new(value.clone()))
        {
            Some(project) => projects.entry(project).or_default().push(member),
            None => standalone.push(member),
        }
    }

    let mut projects: Vec<_> = projects
        .into_iter()
        .map(|(key, mut members)| {
            sort_members(&mut members);
            derive_group(key, members, actions_are_available)
        })
        .collect();
    projects.sort_by(|left, right| compare_casefold(left.key.as_str(), right.key.as_str()));
    sort_members(&mut standalone);

    WorkloadTree {
        projects,
        standalone,
        actions_available: actions_are_available,
    }
}

pub fn filter_workloads(tree: &WorkloadTree, query: &str) -> WorkloadTree {
    let query = query.trim().to_ascii_lowercase();
    if query.is_empty() {
        return tree.clone();
    }
    let projects = tree
        .projects
        .iter()
        .filter_map(|group| {
            let project_matches = group.key.as_str().to_ascii_lowercase().contains(&query);
            let members: Vec<_> = group
                .members
                .iter()
                .filter(|member| project_matches || member_matches(member, &query))
                .cloned()
                .collect();
            (!members.is_empty())
                .then(|| derive_group(group.key.clone(), members, tree.actions_available))
        })
        .collect();
    let standalone = tree
        .standalone
        .iter()
        .filter(|member| member_matches(member, &query))
        .cloned()
        .collect();
    WorkloadTree {
        projects,
        standalone,
        actions_available: tree.actions_available,
    }
}

fn member_matches(member: &ContainerWorkload, query: &str) -> bool {
    member.service.as_str().to_ascii_lowercase().contains(query)
        || member
            .container
            .names
            .iter()
            .any(|name| name.to_ascii_lowercase().contains(query))
        || member
            .container
            .image_reference
            .as_deref()
            .is_some_and(|image| image.to_ascii_lowercase().contains(query))
        || member
            .container
            .id
            .as_str()
            .to_ascii_lowercase()
            .contains(query)
        || member
            .container
            .id
            .display_short()
            .to_ascii_lowercase()
            .contains(query)
}

fn derive_group(
    key: ComposeProjectName,
    members: Vec<ContainerWorkload>,
    actions_are_available: bool,
) -> ComposeProjectGroup {
    let running_count = members
        .iter()
        .filter(|member| {
            matches!(
                member.container.state,
                ContainerState::Running | ContainerState::Paused
            )
        })
        .count();
    let stopped_count = members
        .iter()
        .filter(|member| {
            matches!(
                member.container.state,
                ContainerState::Created | ContainerState::Exited | ContainerState::Dead
            )
        })
        .count();
    let transitioning_count = members
        .iter()
        .filter(|member| is_transitioning(&member.container.state))
        .count();
    let unhealthy_count = members
        .iter()
        .filter(|member| {
            member
                .container
                .health
                .as_deref()
                .is_some_and(|health| health.eq_ignore_ascii_case("unhealthy"))
        })
        .count();
    let mut service_counts = BTreeMap::new();
    for member in &members {
        *service_counts.entry(member.service.clone()).or_default() += 1;
    }
    let state = if !actions_are_available {
        GroupState::Unavailable
    } else if transitioning_count > 0 {
        GroupState::Transitioning
    } else if running_count == members.len() && !members.is_empty() {
        GroupState::Running
    } else if stopped_count == members.len() && !members.is_empty() {
        GroupState::Stopped
    } else {
        GroupState::Mixed
    };
    let eligibility = if actions_are_available {
        GroupActionEligibility {
            start_targets: members
                .iter()
                .filter(|member| member.eligibility.can_start)
                .map(|member| member.container.id.clone())
                .collect(),
            stop_targets: members
                .iter()
                .filter(|member| member.eligibility.can_stop)
                .map(|member| member.container.id.clone())
                .collect(),
            reason: None,
        }
    } else {
        GroupActionEligibility {
            reason: Some(if actions_are_available {
                "A project member is transitioning."
            } else {
                "Docker inventory is not current."
            }),
            ..GroupActionEligibility::default()
        }
    };
    ComposeProjectGroup {
        key,
        members,
        service_counts,
        running_count,
        stopped_count,
        unhealthy_count,
        transitioning_count,
        state,
        eligibility,
    }
}

fn container_eligibility(
    container: &ContainerSummary,
    actions_are_available: bool,
) -> ContainerActionEligibility {
    if !actions_are_available {
        return ContainerActionEligibility {
            reason: Some("Docker inventory is not current."),
            ..ContainerActionEligibility::default()
        };
    }
    if is_transitioning(&container.state) {
        return ContainerActionEligibility {
            reason: Some("This container is transitioning."),
            ..ContainerActionEligibility::default()
        };
    }
    match container.state {
        ContainerState::Created | ContainerState::Exited => ContainerActionEligibility {
            can_start: true,
            can_remove: true,
            ..ContainerActionEligibility::default()
        },
        ContainerState::Dead => ContainerActionEligibility {
            can_remove: true,
            ..ContainerActionEligibility::default()
        },
        ContainerState::Running | ContainerState::Paused => ContainerActionEligibility {
            can_stop: true,
            ..ContainerActionEligibility::default()
        },
        ContainerState::Restarting | ContainerState::Removing | ContainerState::Unknown(_) => {
            ContainerActionEligibility {
                reason: Some("This container state does not support lifecycle actions."),
                ..ContainerActionEligibility::default()
            }
        }
    }
}

fn is_transitioning(state: &ContainerState) -> bool {
    matches!(state, ContainerState::Restarting | ContainerState::Removing)
}

fn sort_members(members: &mut [ContainerWorkload]) {
    members.sort_by(|left, right| {
        compare_casefold(left.service.as_str(), right.service.as_str())
            .then_with(|| compare_casefold(display_name(left), display_name(right)))
            .then_with(|| left.container.id.cmp(&right.container.id))
    });
}

fn display_name(member: &ContainerWorkload) -> &str {
    member
        .container
        .names
        .first()
        .map_or(member.container.id.as_str(), String::as_str)
}

fn compare_casefold(left: &str, right: &str) -> Ordering {
    left.to_ascii_lowercase()
        .cmp(&right.to_ascii_lowercase())
        .then_with(|| left.cmp(right))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{ContainerId, Labels};

    fn container(id: &str, state: ContainerState, labels: Labels) -> ContainerSummary {
        ContainerSummary {
            id: ContainerId::new(id).expect("test ID"),
            names: vec![format!("/{id}")],
            image_reference: Some("example/image:latest".to_owned()),
            image_id: None,
            created_at: None,
            state,
            status: None,
            health: None,
            ports: Vec::new(),
            mounts: Vec::new(),
            networks: Vec::new(),
            labels,
        }
    }

    fn labels(items: &[(&str, &str)]) -> Labels {
        items
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn classifies_compose_projects_and_standalone_once() {
        let tree = classify_workloads(
            &[
                container(
                    "shop-web-1",
                    ContainerState::Running,
                    labels(&[
                        (COMPOSE_PROJECT_LABEL, "shop"),
                        (COMPOSE_SERVICE_LABEL, "web"),
                    ]),
                ),
                container(
                    "shop-web-2",
                    ContainerState::Running,
                    labels(&[
                        (COMPOSE_PROJECT_LABEL, "shop"),
                        (COMPOSE_SERVICE_LABEL, "web"),
                    ]),
                ),
                container(
                    "metrics",
                    ContainerState::Exited,
                    labels(&[(COMPOSE_PROJECT_LABEL, "metrics")]),
                ),
                container("plain", ContainerState::Created, Labels::new()),
            ],
            true,
        );

        assert_eq!(tree.projects.len(), 2);
        assert_eq!(tree.projects[0].key.as_str(), "metrics");
        assert_eq!(
            tree.projects[0].members[0].service.as_str(),
            UNKNOWN_SERVICE
        );
        assert_eq!(tree.projects[1].members.len(), 2);
        assert_eq!(tree.standalone.len(), 1);
        assert_eq!(tree.projects[0].state, GroupState::Stopped);
    }

    #[test]
    fn preserves_case_distinct_projects_and_filters_by_all_fields() {
        let tree = classify_workloads(
            &[
                container(
                    "abcdef0123456789",
                    ContainerState::Running,
                    labels(&[
                        (COMPOSE_PROJECT_LABEL, "Shop"),
                        (COMPOSE_SERVICE_LABEL, "api"),
                    ]),
                ),
                container(
                    "unique",
                    ContainerState::Exited,
                    labels(&[
                        (COMPOSE_PROJECT_LABEL, "shop"),
                        (COMPOSE_SERVICE_LABEL, "worker"),
                    ]),
                ),
            ],
            true,
        );
        assert_eq!(tree.projects.len(), 2);
        let filtered = filter_workloads(&tree, "abcdef012345");
        assert_eq!(filtered.projects.len(), 1);
        assert_eq!(filtered.projects[0].key.as_str(), "Shop");
    }

    #[test]
    fn action_policy_is_conservative_for_stale_and_unknown_states() {
        let unknown = container(
            "unknown",
            ContainerState::Unknown("future".to_owned()),
            Labels::new(),
        );
        let tree = classify_workloads(&[unknown], false);
        let eligibility = &tree.standalone[0].eligibility;
        assert!(!eligibility.can_start && !eligibility.can_stop && !eligibility.can_remove);
    }
}
