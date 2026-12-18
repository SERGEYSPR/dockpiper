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
    pub mounts: Vec<ContainerMountSummary>,
    pub networks: Vec<NetworkAttachment>,
    pub labels: Labels,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct NetworkAttachment {
    pub name: String,
    pub id: Option<NetworkId>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ContainerMountSummary {
    pub mount_type: Option<String>,
    pub name: Option<String>,
    pub source: Option<String>,
    pub destination: Option<String>,
    pub read_only: bool,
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
    pub internal: Option<bool>,
    pub attachable: Option<bool>,
    pub ingress: Option<bool>,
    pub labels: Labels,
    pub ranges: Vec<NetworkRange>,
    /// Engine Containers keys may also identify non-container endpoints.
    /// Missing membership differs from a confirmed empty network.
    pub endpoints: Option<BTreeMap<String, NetworkEndpoint>>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct NetworkRange {
    pub subnet: Option<String>,
    pub gateway: Option<String>,
    pub ip_range: Option<String>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct NetworkEndpoint {
    pub endpoint_id: Option<String>,
    pub name: Option<String>,
    pub ipv4: Option<String>,
    pub ipv6: Option<String>,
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

/// Measured bytes for the three displayed categories. No filesystem quota is implied.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiskUsage {
    pub images: Option<i64>,
    pub volumes: Option<i64>,
    pub exclusive_cache: Option<i64>,
    pub volume_sizes: BTreeMap<VolumeName, i64>,
}

impl DiskUsage {
    pub fn total(&self) -> Option<i64> {
        self.images?
            .checked_add(self.volumes?)?
            .checked_add(self.exclusive_cache?)
    }
}

#[derive(Clone, Debug, Default)]
pub enum UsageState {
    #[default]
    Unrequested,
    Loading,
    Unavailable,
    Measured(std::sync::Arc<DiskUsage>),
    Stale,
}
