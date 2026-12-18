use crate::domain::{ContainerId, Labels, PortBinding};

/// A selection is owned by the details view, not the inventory.  Every
/// asynchronous observation event carries this value so old responses can be
/// discarded safely after a user selects another container.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContainerSelection {
    pub container_id: ContainerId,
    pub generation: u64,
}

#[derive(Clone, Debug)]
pub struct ContainerObservation {
    pub selection: ContainerSelection,
    pub event: ContainerObservationEvent,
}

#[derive(Clone, Debug)]
pub enum ContainerObservationEvent {
    Details(Result<Box<ContainerDetails>, crate::domain::GatewayError>),
    Log(Result<crate::domain::LogRecord, crate::domain::GatewayError>),
    Stats(Result<std::sync::Arc<crate::domain::StatsHistory>, crate::domain::GatewayError>),
    LogsEnded,
    StatsEnded,
}

#[derive(Clone, Eq, PartialEq)]
pub struct ContainerDetails {
    pub id: ContainerId,
    pub name: Option<String>,
    pub created_at: Option<String>,
    pub image: Option<String>,
    pub command: Option<String>,
    pub entrypoint: Vec<String>,
    pub working_dir: Option<String>,
    pub user: Option<String>,
    pub state: ContainerDetailState,
    pub restart_policy: Option<String>,
    pub ports: Vec<PortBinding>,
    pub mounts: Vec<ContainerMount>,
    pub networks: Vec<ContainerNetwork>,
    pub labels: Labels,
    pub environment: Vec<EnvironmentEntry>,
    /// Deliberately retained only by the selected details view. It must not be
    /// included in diagnostics or tracing because it can contain secrets.
    pub(crate) raw_json: String,
    pub(crate) concealed_json: String,
}

impl ContainerDetails {
    pub fn inspect_json(&self, reveal_environment: bool) -> &str {
        if reveal_environment {
            &self.raw_json
        } else {
            &self.concealed_json
        }
    }
}

// Observation messages can be formatted by tracing, even while the user
// explicitly has values revealed. Neither JSON variant belongs in diagnostics.
impl std::fmt::Debug for ContainerDetails {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContainerDetails")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ContainerDetailState {
    pub status: Option<String>,
    pub running: Option<bool>,
    pub health: Option<String>,
    pub exit_code: Option<i64>,
    pub error: Option<String>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub restart_count: Option<i64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContainerMount {
    pub mount_type: Option<String>,
    pub source: Option<String>,
    pub destination: Option<String>,
    pub mode: Option<String>,
    pub writable: Option<bool>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContainerNetwork {
    pub name: String,
    pub ipv4_address: Option<String>,
    pub ipv6_address: Option<String>,
}

#[derive(Clone, Eq, PartialEq)]
pub struct EnvironmentEntry {
    pub name: String,
    pub value: Option<String>,
}

impl std::fmt::Debug for EnvironmentEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.concealed())
    }
}

impl EnvironmentEntry {
    pub fn from_engine(value: &str) -> Self {
        let (name, value) = value
            .split_once('=')
            .map_or((value, None), |(name, value)| (name, Some(value)));
        Self {
            name: name.to_owned(),
            value: value.map(ToOwned::to_owned),
        }
    }

    pub fn concealed(&self) -> String {
        format!("{}=••••••", self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::EnvironmentEntry;

    #[test]
    fn environment_values_are_separated_from_names() {
        assert_eq!(
            EnvironmentEntry::from_engine("TOKEN=secret=value"),
            EnvironmentEntry {
                name: "TOKEN".to_owned(),
                value: Some("secret=value".to_owned()),
            }
        );
    }
}
