use crate::domain::{
    COMPOSE_PROJECT_LABEL, ConnectionGeneration, ContainerId, ContainerMountSummary,
    ContainerState, ContainerSummary, GatewayError, GatewayErrorKind, Labels, ResourceFreshness,
    VolumeName, VolumeSummary,
};
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, collections::BTreeMap, time::SystemTime};

/// Only explicitly named volumes using the local driver's defaults.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NewVolume(VolumeName);

impl NewVolume {
    /// # Errors
    /// Rejects names outside the supported ASCII grammar without normalizing the input.
    pub fn parse(raw: &str) -> Result<Self, GatewayError> {
        if !(2..=255).contains(&raw.len())
            || !raw.as_bytes()[0].is_ascii_alphanumeric()
            || !raw
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
        {
            return Err(GatewayError::new(
                GatewayErrorKind::InvalidRequest,
                "Use 2–255 characters. Start with an ASCII letter or digit and use only letters, digits, dots, underscores or hyphens.",
            ));
        }
        VolumeName::new(raw).map(Self).ok_or_else(|| {
            GatewayError::new(
                GatewayErrorKind::InvalidRequest,
                "A volume name is required.",
            )
        })
    }

    pub fn name(&self) -> &VolumeName {
        &self.0
    }

    pub(crate) fn duplicate() -> GatewayError {
        GatewayError::new(
            GatewayErrorKind::Conflict,
            "This volume name is already in use. Choose another name.",
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VolumeDetails {
    pub name: VolumeName,
    pub driver: Option<String>,
    pub mount_point: Option<String>,
    pub created_at: Option<String>,
    pub scope: Option<String>,
    pub labels: Labels,
    pub options: BTreeMap<String, String>,
    pub status: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VolumeAttachment {
    pub container_id: ContainerId,
    pub container_name: String,
    pub project: Option<String>,
    pub state: ContainerState,
    pub destination: Option<String>,
    pub read_only: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VolumeView {
    pub summary: VolumeSummary,
    pub attachments: Vec<VolumeAttachment>,
}

impl VolumeView {
    pub fn can_remove(
        &self,
        volumes_freshness: ResourceFreshness,
        containers_freshness: ResourceFreshness,
        connected: bool,
    ) -> bool {
        connected
            && matches!(volumes_freshness, ResourceFreshness::Fresh)
            && matches!(containers_freshness, ResourceFreshness::Fresh)
            && self.attachments.is_empty()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VolumeRemovalPlan {
    pub connection_generation: ConnectionGeneration,
    pub captured_at: SystemTime,
    pub volume_name: VolumeName,
    pub known_attachments: Vec<VolumeAttachment>,
}

impl VolumeRemovalPlan {
    pub fn confirmation_matches(&self, input: &str) -> bool {
        input == self.volume_name.as_str()
    }
}

#[derive(Clone, Debug)]
pub struct VolumeRemovalResult {
    pub plan: VolumeRemovalPlan,
    pub error: Option<GatewayError>,
}

impl VolumeRemovalResult {
    pub fn unavailable(plan: VolumeRemovalPlan, error: GatewayError) -> Self {
        Self {
            plan,
            error: Some(error),
        }
    }
}

impl ContainerMountSummary {
    pub fn is_volume(&self) -> bool {
        self.mount_type
            .as_deref()
            .is_some_and(|kind| kind.eq_ignore_ascii_case("volume"))
    }
}

pub fn project_volumes(
    volumes: &[VolumeSummary],
    containers: &[ContainerSummary],
) -> Vec<VolumeView> {
    let mut views = BTreeMap::<VolumeName, VolumeView>::new();
    for volume in volumes {
        views
            .entry(volume.name.clone())
            .or_insert_with(|| VolumeView {
                summary: volume.clone(),
                attachments: Vec::new(),
            });
    }

    for container in containers {
        for mount in &container.mounts {
            if !mount.is_volume() {
                continue;
            }
            let Some(volume_name) = mount.name.as_deref().and_then(VolumeName::new) else {
                continue;
            };
            let Some(view) = views.get_mut(&volume_name) else {
                continue;
            };
            view.attachments.push(VolumeAttachment {
                container_id: container.id.clone(),
                container_name: container.names.first().map_or_else(
                    || container.id.display_short().to_owned(),
                    |name| name.strip_prefix('/').unwrap_or(name).to_owned(),
                ),
                project: container
                    .labels
                    .get(COMPOSE_PROJECT_LABEL)
                    .filter(|value| !value.trim().is_empty())
                    .cloned(),
                state: container.state.clone(),
                destination: mount.destination.clone(),
                read_only: mount.read_only,
            });
        }
    }

    for view in views.values_mut() {
        view.attachments.sort_by(|left, right| {
            compare_text(&left.container_name, &right.container_name)
                .then_with(|| left.container_id.cmp(&right.container_id))
                .then_with(|| left.destination.cmp(&right.destination))
        });
        view.attachments.dedup();
    }
    let mut views: Vec<_> = views.into_values().collect();
    views.sort_by(|left, right| {
        compare_text(left.summary.name.as_str(), right.summary.name.as_str())
    });
    views
}

/// Captures a removal target from independently refreshed volume and container inventories.
///
/// # Errors
///
/// Returns an error when inventory is stale, the exact volume disappeared, or any running or
/// stopped container is attached to it.
#[allow(clippy::too_many_arguments)]
pub fn build_volume_removal_plan(
    generation: ConnectionGeneration,
    captured_at: SystemTime,
    volume_name: &VolumeName,
    volumes: &[VolumeSummary],
    volumes_freshness: ResourceFreshness,
    containers: &[ContainerSummary],
    containers_freshness: ResourceFreshness,
) -> Result<VolumeRemovalPlan, GatewayError> {
    if !matches!(volumes_freshness, ResourceFreshness::Fresh)
        || !matches!(containers_freshness, ResourceFreshness::Fresh)
    {
        return Err(GatewayError::new(
            GatewayErrorKind::InvalidRequest,
            "Refresh volumes and containers before removing a volume.",
        ));
    }
    let views = project_volumes(volumes, containers);
    let volume = views
        .into_iter()
        .find(|volume| &volume.summary.name == volume_name)
        .ok_or_else(|| {
            GatewayError::new(
                GatewayErrorKind::NotFound,
                "The selected volume no longer exists.",
            )
        })?;
    if !volume.attachments.is_empty() {
        let attachments = volume
            .attachments
            .iter()
            .map(|attachment| {
                format!(
                    "{} at {}",
                    attachment.container_name,
                    attachment
                        .destination
                        .as_deref()
                        .unwrap_or("an unknown path")
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        return Err(GatewayError::new(
            GatewayErrorKind::Conflict,
            format!("This volume is attached to container mount(s): {attachments}."),
        ));
    }
    Ok(VolumeRemovalPlan {
        connection_generation: generation,
        captured_at,
        volume_name: volume.summary.name,
        known_attachments: volume.attachments,
    })
}

fn compare_text(left: &str, right: &str) -> Ordering {
    left.to_ascii_lowercase()
        .cmp(&right.to_ascii_lowercase())
        .then_with(|| left.cmp(right))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ContainerMountSummary;

    #[test]
    fn new_volume_names_are_exact_and_never_implicit() {
        for raw in [
            "",
            " ",
            "a",
            " a",
            ".a",
            "-a",
            "_a",
            "a ",
            "a/b",
            "a:b",
            r"a\b",
            "a?",
            "a#b",
            "éa",
            &"a".repeat(256),
        ] {
            assert_eq!(
                NewVolume::parse(raw).unwrap_err().kind,
                GatewayErrorKind::InvalidRequest,
                "{raw:?}"
            );
        }
        for raw in ["0a", "Ab_cd.12-3", &"A".repeat(255)] {
            assert_eq!(NewVolume::parse(raw).unwrap().name().as_str(), raw);
        }
    }

    fn volume(name: &str) -> VolumeSummary {
        VolumeSummary {
            name: VolumeName::new(name).expect("volume name"),
            driver: Some("local".to_owned()),
            mount_point: None,
            created_at: None,
            scope: Some("local".to_owned()),
            labels: Labels::new(),
            options: BTreeMap::new(),
            status: BTreeMap::new(),
        }
    }

    fn container(
        id: &str,
        state: ContainerState,
        mounts: Vec<ContainerMountSummary>,
    ) -> ContainerSummary {
        ContainerSummary {
            id: ContainerId::new(id).expect("container ID"),
            names: vec![format!("/{id}")],
            image_reference: None,
            image_id: None,
            created_at: None,
            state,
            status: None,
            health: None,
            ports: Vec::new(),
            mounts,
            networks: Vec::new(),
            labels: Labels::new(),
        }
    }

    fn mount(
        kind: &str,
        name: Option<&str>,
        destination: &str,
        read_only: bool,
    ) -> ContainerMountSummary {
        ContainerMountSummary {
            mount_type: Some(kind.to_owned()),
            name: name.map(str::to_owned),
            source: Some("/host/source".to_owned()),
            destination: Some(destination.to_owned()),
            read_only,
        }
    }

    #[test]
    fn projects_running_and_stopped_volume_mounts_but_not_binds_or_tmpfs() {
        let views = project_volumes(
            &[volume("data")],
            &[
                container(
                    "running",
                    ContainerState::Running,
                    vec![mount("volume", Some("data"), "/var/lib/data", false)],
                ),
                container(
                    "stopped",
                    ContainerState::Exited,
                    vec![mount("volume", Some("data"), "/backup", true)],
                ),
                container(
                    "bind",
                    ContainerState::Running,
                    vec![mount("bind", Some("data"), "/var/lib/data", false)],
                ),
                container(
                    "tmpfs",
                    ContainerState::Running,
                    vec![mount("tmpfs", None, "/tmp", false)],
                ),
            ],
        );

        assert_eq!(views.len(), 1);
        assert_eq!(views[0].attachments.len(), 2);
        assert_eq!(views[0].attachments[0].container_name, "running");
        assert_eq!(views[0].attachments[1].container_name, "stopped");
        assert!(views[0].attachments[1].read_only);
        assert_eq!(views[0].attachments[1].state, ContainerState::Exited);
        assert_eq!(views[0].attachments[0].project, None);
    }

    #[test]
    fn identical_names_do_not_merge_projects_or_mount_paths() {
        let mut first = container(
            "first",
            ContainerState::Running,
            vec![
                mount("volume", Some("data"), "/rw", false),
                mount("volume", Some("data"), "/ro", true),
            ],
        );
        first
            .labels
            .insert(COMPOSE_PROJECT_LABEL.into(), "Shop".into());
        let mut second = container(
            "second",
            ContainerState::Exited,
            vec![mount("volume", Some("data"), "/ro", true)],
        );
        second.names.clone_from(&first.names);
        second
            .labels
            .insert(COMPOSE_PROJECT_LABEL.into(), "shop".into());
        let views = project_volumes(&[volume("data")], &[second, first]);
        let attachments = &views[0].attachments;
        assert_eq!(attachments.len(), 3);
        assert_eq!(attachments[0].project.as_deref(), Some("Shop"));
        assert_eq!(attachments[1].destination.as_deref(), Some("/rw"));
        assert_eq!(attachments[2].container_id.as_str(), "second");
        assert_eq!(attachments[2].project.as_deref(), Some("shop"));
        assert_eq!(attachments[2].state, ContainerState::Exited);
    }

    #[test]
    fn missing_named_volume_is_not_fabricated_from_a_mount() {
        assert!(
            project_volumes(
                &[],
                &[container(
                    "orphan",
                    ContainerState::Running,
                    vec![mount("volume", Some("missing"), "/data", false)]
                )]
            )
            .is_empty()
        );
    }

    #[test]
    fn removal_requires_both_inventories_fresh_and_no_attachment() {
        let name = VolumeName::new("data").expect("name");
        let used = container(
            "stopped",
            ContainerState::Exited,
            vec![mount("volume", Some("data"), "/data", false)],
        );
        let error = build_volume_removal_plan(
            ConnectionGeneration::default(),
            SystemTime::now(),
            &name,
            &[volume("data")],
            ResourceFreshness::Fresh,
            &[used],
            ResourceFreshness::Fresh,
        )
        .expect_err("used volume");
        assert_eq!(error.kind, GatewayErrorKind::Conflict);

        let stale = build_volume_removal_plan(
            ConnectionGeneration::default(),
            SystemTime::now(),
            &name,
            &[volume("data")],
            ResourceFreshness::Stale,
            &[],
            ResourceFreshness::Fresh,
        )
        .expect_err("stale inventory");
        assert_eq!(stale.kind, GatewayErrorKind::InvalidRequest);
    }

    #[test]
    fn volume_names_sort_stably_case_insensitively() {
        let views = project_volumes(&[volume("zeta"), volume("Alpha")], &[]);
        assert_eq!(
            views
                .iter()
                .map(|view| view.summary.name.as_str())
                .collect::<Vec<_>>(),
            ["Alpha", "zeta"]
        );
    }

    #[test]
    fn removal_confirmation_requires_the_exact_name() {
        let plan = VolumeRemovalPlan {
            connection_generation: ConnectionGeneration::default(),
            captured_at: SystemTime::now(),
            volume_name: VolumeName::new("Database_Data").expect("name"),
            known_attachments: Vec::new(),
        };
        assert!(plan.confirmation_matches("Database_Data"));
        assert!(!plan.confirmation_matches("database_data"));
        assert!(!plan.confirmation_matches("Database_Data "));
    }
}
