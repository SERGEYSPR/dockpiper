use crate::domain::{ContainerId, ImageId, NetworkId, VolumeName};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum ResourceCategoryKind {
    Containers,
    Images,
    Volumes,
    Networks,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum DockerEventAction {
    Create,
    Start,
    Stop,
    Die,
    Destroy,
    Remove,
    Connect,
    Disconnect,
    Update,
    Unknown(String),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct EventCursor(pub String);

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DockerEvent {
    pub category: ResourceCategoryKind,
    pub action: DockerEventAction,
    pub actor_id: String,
    pub attributes: BTreeMap<String, String>,
    pub timestamp_seconds: i64,
}

impl DockerEvent {
    pub fn invalidated_category(&self) -> ResourceCategoryKind {
        self.category
    }
}

#[allow(dead_code)]
fn _typed_ids_stay_domain_owned(
    _container: ContainerId,
    _image: ImageId,
    _volume: VolumeName,
    _network: NetworkId,
) {
}
