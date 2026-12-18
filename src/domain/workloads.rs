use crate::domain::{ContainerId, ContainerState, ContainerSummary, ResourceFreshness};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};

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
        let member = ContainerWorkload::new(container, actions_are_available);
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
    standalone.sort_by(compare_display_names);

    WorkloadTree {
        projects,
        standalone,
        actions_available: actions_are_available,
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WorkloadMode {
    #[default]
    Grouped,
    Flat,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WorkloadStatus {
    #[default]
    All,
    Running,
    Stopped,
}

impl WorkloadStatus {
    fn matches(self, state: &ContainerState) -> bool {
        match self {
            Self::All => true,
            Self::Running => matches!(state, ContainerState::Running | ContainerState::Paused),
            Self::Stopped => matches!(
                state,
                ContainerState::Created | ContainerState::Exited | ContainerState::Dead
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WorkloadCounts {
    pub total: usize,
    pub running: usize,
    pub stopped: usize,
}

impl WorkloadCounts {
    fn add(&mut self, state: &ContainerState) {
        self.total += 1;
        self.running += usize::from(WorkloadStatus::Running.matches(state));
        self.stopped += usize::from(WorkloadStatus::Stopped.matches(state));
    }
}

/// Keep action targets and aggregate state on the original project, even when
/// only one replica matches the filters.
pub struct MatchingProject<'a> {
    pub group: &'a ComposeProjectGroup,
    pub members: Vec<&'a ContainerWorkload>,
}

pub struct WorkloadProjection<'a> {
    pub projects: Vec<MatchingProject<'a>>,
    pub standalone: Vec<&'a ContainerWorkload>,
    pub matching: WorkloadCounts,
    pub inventory: WorkloadCounts,
    pub searching: bool,
    pub filtered: bool,
}

#[derive(Debug, Eq, PartialEq)]
pub enum WorkloadRow<'a> {
    Project {
        group: &'a ComposeProjectGroup,
        matching: usize,
        expanded: bool,
    },
    Standalone {
        matching: usize,
    },
    Container {
        member: &'a ContainerWorkload,
        project_child: bool,
    },
}

impl<'a> WorkloadProjection<'a> {
    pub fn rows(
        &self,
        mode: WorkloadMode,
        remembered: &BTreeSet<ComposeProjectName>,
    ) -> Vec<WorkloadRow<'a>> {
        let mut rows = Vec::new();
        if mode == WorkloadMode::Flat {
            let mut members = self
                .projects
                .iter()
                .flat_map(|project| &project.members)
                .chain(&self.standalone)
                .copied()
                .collect::<Vec<_>>();
            members.sort_by(|left, right| compare_display_names(left, right));
            rows.extend(members.into_iter().map(|member| WorkloadRow::Container {
                member,
                project_child: false,
            }));
            return rows;
        }

        for project in &self.projects {
            let expanded = self.searching || remembered.contains(&project.group.key);
            rows.push(WorkloadRow::Project {
                group: project.group,
                matching: project.members.len(),
                expanded,
            });
            if expanded {
                rows.extend(project.members.iter().map(|member| WorkloadRow::Container {
                    member,
                    project_child: true,
                }));
            }
        }
        if !self.standalone.is_empty() {
            rows.push(WorkloadRow::Standalone {
                matching: self.standalone.len(),
            });
            rows.extend(self.standalone.iter().map(|member| WorkloadRow::Container {
                member,
                project_child: false,
            }));
        }
        rows
    }
}

pub fn filter_workloads<'a>(tree: &'a WorkloadTree, query: &str) -> WorkloadProjection<'a> {
    tree.filter(query, WorkloadStatus::All)
}

impl WorkloadTree {
    pub fn filter(&self, query: &str, status: WorkloadStatus) -> WorkloadProjection<'_> {
        let query = query.trim().to_ascii_lowercase();
        let mut matching = WorkloadCounts::default();
        let mut inventory = WorkloadCounts::default();
        let mut include = |member: &ContainerWorkload, project_matches: bool| {
            let state = &member.container.state;
            inventory.add(state);
            if status.matches(state)
                && (query.is_empty() || project_matches || member_matches(member, &query))
            {
                matching.add(state);
                true
            } else {
                false
            }
        };
        let projects = self
            .projects
            .iter()
            .filter_map(|group| {
                let project_matches = group.key.as_str().to_ascii_lowercase().contains(&query);
                let members: Vec<_> = group
                    .members
                    .iter()
                    .filter(|member| include(member, project_matches))
                    .collect();
                (!members.is_empty()).then_some(MatchingProject { group, members })
            })
            .collect();
        let standalone = self
            .standalone
            .iter()
            .filter(|member| include(member, false))
            .collect();
        WorkloadProjection {
            projects,
            standalone,
            matching,
            inventory,
            searching: !query.is_empty(),
            filtered: !query.is_empty() || status != WorkloadStatus::All,
        }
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
        .filter(|member| WorkloadStatus::Running.matches(&member.container.state))
        .count();
    let stopped_count = members
        .iter()
        .filter(|member| WorkloadStatus::Stopped.matches(&member.container.state))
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
            .then_with(|| compare_casefold(left.display_name(), right.display_name()))
            .then_with(|| left.container.id.cmp(&right.container.id))
    });
}

fn compare_display_names(left: &ContainerWorkload, right: &ContainerWorkload) -> Ordering {
    left.display_name()
        .to_ascii_lowercase()
        .cmp(&right.display_name().to_ascii_lowercase())
        .then_with(|| left.container.id.cmp(&right.container.id))
}

impl ContainerWorkload {
    pub fn can_restart(&self) -> bool {
        self.eligibility.can_stop && self.container.state == ContainerState::Running
    }
    pub(crate) fn new(container: &ContainerSummary, actions_are_available: bool) -> Self {
        let service = ComposeServiceName::from_label(
            container
                .labels
                .get(COMPOSE_SERVICE_LABEL)
                .map(String::as_str),
        );
        Self {
            container: container.clone(),
            service,
            eligibility: container_eligibility(container, actions_are_available),
        }
    }

    pub fn display_name(&self) -> &str {
        self.container
            .names
            .first()
            .map_or(self.container.id.as_str(), |name| {
                name.strip_prefix('/').unwrap_or(name)
            })
    }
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
        assert_eq!(filtered.projects[0].group.key.as_str(), "Shop");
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
    fn row_ids<'a>(rows: &[WorkloadRow<'a>]) -> Vec<&'a str> {
        rows.iter()
            .filter_map(|row| match row {
                WorkloadRow::Container { member, .. } => Some(member.container.id.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn grouped_sections_are_distinct_and_flat_ties_use_full_ids() {
        let project = |name| labels(&[(COMPOSE_PROJECT_LABEL, name)]);
        let mut a = container(
            "aaaaaaaabbbb2",
            ContainerState::Exited,
            project("Standalone"),
        );
        a.names = vec!["/Alpha".into()];
        let mut b = container("aaaaaaaabbbb1", ContainerState::Running, Labels::new());
        b.names = vec!["/alpha".into()];
        let tree = classify_workloads(
            &[
                container("zulu", ContainerState::Running, project("shop")),
                a,
                b,
                container("bravo", ContainerState::Created, project("Shop")),
                container(
                    "gamma",
                    ContainerState::Running,
                    labels(&[(COMPOSE_SERVICE_LABEL, "aaa")]),
                ),
            ],
            true,
        );
        let all = tree.filter("", WorkloadStatus::All);
        let expanded = tree
            .projects
            .iter()
            .map(|group| group.key.clone())
            .collect();
        let grouped = all.rows(WorkloadMode::default(), &expanded);
        assert_eq!(
            tree.projects
                .iter()
                .map(|group| group.key.as_str())
                .collect::<Vec<_>>(),
            ["Shop", "shop", "Standalone"]
        );
        assert!(
            matches!(grouped[4], WorkloadRow::Project { group, .. } if group.key.as_str() == "Standalone" && group.state == GroupState::Stopped)
        );
        assert!(matches!(
            grouped[6],
            WorkloadRow::Standalone { matching: 2 }
        ));
        assert_eq!(
            row_ids(&grouped),
            ["bravo", "zulu", "aaaaaaaabbbb2", "aaaaaaaabbbb1", "gamma"]
        );
        let flat = all.rows(WorkloadMode::Flat, &expanded);
        assert_eq!(flat.len(), 5);
        assert_eq!(
            row_ids(&flat),
            ["aaaaaaaabbbb1", "aaaaaaaabbbb2", "bravo", "gamma", "zulu"]
        );
    }

    #[test]
    fn search_and_status_keep_full_project_actions_and_restore_disclosure() {
        let web = labels(&[
            (COMPOSE_PROJECT_LABEL, "shop"),
            (COMPOSE_SERVICE_LABEL, "web"),
        ]);
        let tree = classify_workloads(
            &[
                container("replica-2", ContainerState::Exited, web.clone()),
                container("replica-1", ContainerState::Running, web),
                container(
                    "db",
                    ContainerState::Created,
                    labels(&[(COMPOSE_PROJECT_LABEL, "shop")]),
                ),
            ],
            true,
        );
        let remembered = BTreeSet::new();
        let visible = tree.filter(" WEB ", WorkloadStatus::Stopped);
        let rows = visible.rows(WorkloadMode::Grouped, &remembered);
        assert_eq!(row_ids(&rows), ["replica-2"]);
        assert_eq!(rows.len(), 2);
        let WorkloadRow::Project {
            group,
            matching: 1,
            expanded: true,
        } = rows[0]
        else {
            panic!("matching child should reveal its project");
        };
        assert_eq!(group.state, GroupState::Mixed);
        assert_eq!(
            group.service_counts[&ComposeServiceName::from_label(Some("web"))],
            2
        );
        assert_eq!(group.eligibility.start_targets.len(), 2);
        assert_eq!(group.eligibility.stop_targets[0].as_str(), "replica-1");
        assert_eq!(
            tree.filter("SHOP", WorkloadStatus::Stopped).matching.total,
            2
        );
        assert_eq!(
            tree.filter("replica-2", WorkloadStatus::Running)
                .matching
                .total,
            0
        );
        let cleared = tree.filter(" ", WorkloadStatus::All);
        assert_eq!(cleared.matching.total, 3);
        assert!(matches!(
            cleared.rows(WorkloadMode::Grouped, &remembered).as_slice(),
            [WorkloadRow::Project {
                expanded: false,
                ..
            }]
        ));
    }

    #[test]
    fn eight_containers_keep_counts_and_expansion_across_modes_and_refresh() {
        let mut values = [
            "web", "api", "db", "worker", "redis", "grafana", "mailpit", "registry",
        ]
        .map(|name| {
            let project = match name {
                "web" | "api" | "db" => Some("storefront"),
                "worker" | "redis" => Some("analytics"),
                _ => None,
            };
            let metadata = project
                .map(|project| {
                    labels(&[
                        (COMPOSE_PROJECT_LABEL, project),
                        (COMPOSE_SERVICE_LABEL, name),
                    ])
                })
                .unwrap_or_default();
            let state = if matches!(name, "worker" | "mailpit") {
                ContainerState::Exited
            } else {
                ContainerState::Running
            };
            container(name, state, metadata)
        });
        let tree = classify_workloads(&values, true);
        let expanded = tree
            .projects
            .iter()
            .map(|group| group.key.clone())
            .collect();
        let expected = WorkloadCounts {
            total: 8,
            running: 6,
            stopped: 2,
        };
        let original = tree.filter("", WorkloadStatus::All);
        let rows = original.rows(WorkloadMode::Grouped, &expanded);
        assert_eq!(original.matching, expected);
        assert_eq!(
            row_ids(&rows),
            [
                "redis", "worker", "api", "db", "web", "grafana", "mailpit", "registry"
            ]
        );
        let stopped = tree.filter("", WorkloadStatus::Stopped);
        assert_eq!(stopped.inventory, expected);
        assert_eq!(
            stopped.matching,
            WorkloadCounts {
                total: 2,
                running: 0,
                stopped: 2
            }
        );
        assert_eq!(
            row_ids(&stopped.rows(WorkloadMode::Grouped, &expanded)),
            ["worker", "mailpit"]
        );
        assert_eq!(
            row_ids(&stopped.rows(WorkloadMode::Flat, &expanded)),
            ["mailpit", "worker"]
        );
        values.reverse();
        let refreshed = classify_workloads(&values, true);
        let cleared = refreshed.filter("", WorkloadStatus::All);
        assert_eq!(cleared.matching, expected);
        assert_eq!(cleared.rows(WorkloadMode::Grouped, &expanded), rows);
        assert_eq!(
            row_ids(&cleared.rows(WorkloadMode::Flat, &expanded)),
            [
                "api", "db", "grafana", "mailpit", "redis", "registry", "web", "worker"
            ]
        );
    }

    #[test]
    fn status_counts_follow_group_policy_even_if_inventory_is_stale() {
        let values = [
            ContainerState::Paused,
            ContainerState::Dead,
            ContainerState::Restarting,
            ContainerState::Removing,
            ContainerState::Unknown("future".into()),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, state)| container(&index.to_string(), state, Labels::new()))
        .collect::<Vec<_>>();
        let tree = classify_workloads(&values, false);
        assert_eq!(
            tree.filter("", WorkloadStatus::All).matching,
            WorkloadCounts {
                total: 5,
                running: 1,
                stopped: 1
            }
        );
        assert_eq!(tree.filter("", WorkloadStatus::Running).matching.total, 1);
        assert_eq!(tree.filter("", WorkloadStatus::Stopped).matching.total, 1);
    }

    #[test]
    fn bulk_selection_intersects_visible_rows_and_rechecks_full_ids() {
        use crate::domain::{BulkAction, BulkSelection};
        let running = container(
            "api",
            ContainerState::Running,
            labels(&[(COMPOSE_PROJECT_LABEL, "web")]),
        );
        let stopped = container("worker", ContainerState::Exited, Labels::new());
        let dead = container("dead", ContainerState::Dead, Labels::new());
        let busy = container("busy", ContainerState::Running, Labels::new());
        let in_flight = BTreeSet::from([busy.id.clone()]);
        let tree = classify_workloads(&[running.clone(), stopped.clone(), dead, busy], true);
        let rows = |query, status| {
            tree.filter(query, status)
                .rows(WorkloadMode::Grouped, &BTreeSet::new())
        };
        let mut selection = BulkSelection::default();
        selection.reconcile(&rows("", WorkloadStatus::All), &in_flight, true);
        selection.select(None, true);
        assert_eq!(selection.counts(), (1, 1));
        assert_eq!(
            selection.request(BulkAction::Start).targets[0].container_id,
            stopped.id
        );
        assert!(selection.request(BulkAction::Stop).targets.is_empty());

        // Searching reveals a collapsed member. Hidden checks never return.
        selection.reconcile(&rows("api", WorkloadStatus::Running), &in_flight, true);
        assert_eq!(selection.counts(), (0, 1));
        selection.select(Some(&running.id), true);
        let review = selection.request(BulkAction::Stop);
        assert_eq!(review.targets[0].container_id, running.id);
        let flat = tree
            .filter("", WorkloadStatus::All)
            .rows(WorkloadMode::Flat, &BTreeSet::new());
        selection.reconcile(&flat, &in_flight, true);
        assert_eq!(selection.counts(), (1, 2));
        selection.select(None, true);
        assert_eq!(selection.request(BulkAction::Stop), review);
        assert_eq!(selection.count_for(BulkAction::Start), 1);

        selection.reconcile(&flat, &in_flight, false);
        assert!(selection.request(BulkAction::Stop).targets.is_empty());
        let mut replacement = running;
        replacement.id = ContainerId::new("different").unwrap();
        let tree = classify_workloads(&[replacement, stopped], true);
        let flat = tree
            .filter("", WorkloadStatus::All)
            .rows(WorkloadMode::Flat, &BTreeSet::new());
        selection.reconcile(&flat, &in_flight, true);
        assert_eq!(selection.counts(), (1, 2));
        assert!(selection.request(BulkAction::Stop).targets.is_empty());
        assert_eq!(selection.count_for(BulkAction::Start), 1);
    }
}
