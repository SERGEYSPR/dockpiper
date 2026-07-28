use crate::domain::GatewayError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct ConnectionGeneration(pub u64);

impl ConnectionGeneration {
    #[must_use]
    pub fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum EngineEndpoint {
    UnixSocket(PathBuf),
}

impl EngineEndpoint {
    pub fn unix_socket(path: impl Into<PathBuf>) -> Self {
        Self::UnixSocket(path.into())
    }

    pub fn socket_path(&self) -> &Path {
        match self {
            Self::UnixSocket(path) => path,
        }
    }

    pub fn display(&self) -> String {
        self.socket_path().display().to_string()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ConnectionInfo {
    pub endpoint_display: String,
    pub engine_version: String,
    pub api_version: String,
    pub operating_system: Option<String>,
    pub rootless_hint: Option<bool>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConnectionState {
    Disconnected(GatewayError),
    Connecting,
    Connected(ConnectionInfo),
    Reconnecting {
        last_error: GatewayError,
        attempt: u32,
    },
}
