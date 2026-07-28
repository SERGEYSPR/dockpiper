use crate::domain::{ContainerId, ImageId, NetworkId, VolumeName};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Labels = BTreeMap<String, String>;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ContainerState {
    Created,
    Running,
    Paused,
    Restarting,
    Removing,
    Exited,
    Dead,
    Unknown(String),
}

impl ContainerState {
    pub fn from_engine(value: Option<&str>) -> Self {
        match value.unwrap_or_default().to_ascii_lowercase().as_str() {
            "created" => Self::Created,
            "running" => Self::Running,
            "paused" => Self::Paused,
            "restarting" => Self::Restarting,
            "removing" => Self::Removing,
            "exited" => Self::Exited,
            "dead" => Self::Dead,
            unknown => Self::Unknown(unknown.to_owned()),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PortBinding {
    pub private_port: u16,
    pub public_port: Option<u16>,
    pub protocol: Option<String>,
    pub host_ip: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ContainerSummary {
    pub id: ContainerId,
    pub names: Vec<String>,
    pub image_reference: Option<String>,
    pub image_id: Option<ImageId>,
    pub created_at: Option<i64>,
    pub state: ContainerState,
    pub status: Option<String>,
    pub health: Option<String>,
    pub ports: Vec<PortBinding>,
    pub mounts: Vec<String>,
    pub networks: Vec<String>,
    pub labels: Labels,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ImageSummary {
    pub id: ImageId,
    pub repository_tags: Vec<String>,
    pub digests: Vec<String>,
    pub created_at: Option<i64>,
    pub size_bytes: Option<i64>,
    pub labels: Labels,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VolumeSummary {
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
pub struct NetworkSummary {
    pub id: NetworkId,
    pub name: String,
    pub driver: Option<String>,
    pub scope: Option<String>,
    pub internal: bool,
    pub attachable: bool,
    pub ingress: bool,
    pub labels: Labels,
    pub attached_endpoint_ids: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::ContainerState;

    #[test]
    fn unknown_container_state_is_preserved() {
        assert_eq!(
            ContainerState::from_engine(Some("future-state")),
            ContainerState::Unknown("future-state".to_owned())
        );
    }
}
