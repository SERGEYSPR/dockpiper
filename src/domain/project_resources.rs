use super::{
    ComposeProjectName, InventorySnapshot, NetworkId, ResourceCategoryKind, VolumeName,
    belongs_to_project,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum ResourceLink {
    Network(NetworkId),
    Volume(VolumeName),
}

impl ResourceLink {
    pub fn category(&self) -> ResourceCategoryKind {
        match self {
            Self::Network(_) => ResourceCategoryKind::Networks,
            Self::Volume(_) => ResourceCategoryKind::Volumes,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectResource {
    pub name: String,
    pub network_id: Option<NetworkId>,
    pub link: Option<ResourceLink>,
    pub members: Vec<String>,
    pub shared: bool,
    pub compose_owned: bool,
}

#[derive(Default)]
struct Usage {
    members: BTreeMap<String, String>,
    shared: bool,
}

/// Only project members establish a relationship. Other containers can
/// establish sharing, but attachment never changes the deletion plan.
pub fn project_resources(
    snapshot: &InventorySnapshot,
    project: &ComposeProjectName,
    category: ResourceCategoryKind,
) -> Vec<ProjectResource> {
    let networks: BTreeMap<_, _> = snapshot
        .networks
        .values
        .iter()
        .map(|n| (&n.id, n))
        .collect();
    let volumes: BTreeSet<_> = snapshot
        .volumes
        .values
        .iter()
        .map(|v| v.name.as_str())
        .collect();
    let mut usage = BTreeMap::<(String, Option<NetworkId>), Usage>::new();
    for container in &snapshot.containers.values {
        let member = belongs_to_project(&container.labels, project);
        let mut record = |name: &str, id: Option<NetworkId>| {
            let item = usage.entry((name.to_owned(), id)).or_default();
            if member {
                let display = container.names.first().map_or_else(
                    || container.id.display_short(),
                    |name| name.trim_start_matches('/'),
                );
                item.members
                    .insert(container.id.to_string(), display.to_owned());
            } else {
                item.shared = true;
            }
        };
        match category {
            ResourceCategoryKind::Networks => {
                for attachment in &container.networks {
                    // Names may collide or be reused after a network is removed.
                    let network = attachment.id.as_ref().and_then(|id| networks.get(id));
                    record(
                        network.map_or(&attachment.name, |n| &n.name),
                        attachment.id.clone(),
                    );
                }
            }
            ResourceCategoryKind::Volumes => {
                for mount in container.mounts.iter().filter(|mount| mount.is_volume()) {
                    record(mount.name.as_deref().unwrap_or_default(), None);
                }
            }
            _ => return Vec::new(),
        }
    }
    let mut rows = Vec::new();
    for ((name, network_id), usage) in usage {
        if usage.members.is_empty() {
            continue;
        }
        let network = network_id.as_ref().and_then(|id| networks.get(id));
        let link = match category {
            ResourceCategoryKind::Networks => network.map(|n| ResourceLink::Network(n.id.clone())),
            ResourceCategoryKind::Volumes if volumes.contains(name.as_str()) => {
                VolumeName::new(&name).map(ResourceLink::Volume)
            }
            _ => None,
        };
        let mut members: Vec<_> = usage.members.into_values().collect();
        members.sort();
        rows.push(ProjectResource {
            name,
            network_id,
            shared: link.is_some() && usage.shared,
            compose_owned: network.is_some_and(|n| belongs_to_project(&n.labels, project)),
            link,
            members,
        });
    }
    rows
}
