use crate::domain::{GatewayError, GatewayErrorKind};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EndpointSource {
    Ssh,
    Configured,
    Environment,
    Rootless,
    System,
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct ConnectionGeneration(pub u64);

impl ConnectionGeneration {
    #[must_use]
    pub fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SshProfile {
    pub user: String,
    pub host: String,
    pub port: String,
    pub socket: String,
}

impl Default for SshProfile {
    fn default() -> Self {
        Self {
            user: String::new(),
            host: String::new(),
            port: "22".into(),
            socket: "/var/run/docker.sock".into(),
        }
    }
}

impl SshProfile {
    pub fn identity(&self) -> String {
        format!("{}@{}:{}", self.user, self.host, self.port)
    }

    /// # Errors
    /// Limit inputs to literal OpenSSH argument components. In particular
    /// never allow another forward field, option, token expansion or URI.
    pub fn validate(&self) -> Result<(), GatewayError> {
        fn word(value: &str) -> bool {
            !value.is_empty()
                && value
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        }
        let invalid = |message| GatewayError::new(GatewayErrorKind::InvalidRequest, message);
        if !word(&self.user) || self.user.starts_with('-') || self.user.len() > 64 {
            return Err(invalid("Enter a Unix username without a host or password."));
        }
        if self.host.len() > 253
            || self.host.split('.').any(|label| {
                !word(label)
                    || label.len() > 63
                    || label.contains('_')
                    || label.starts_with('-')
                    || label.ends_with('-')
            })
        {
            return Err(invalid(
                "Enter a DNS hostname or IPv4 address without a port.",
            ));
        }
        if !matches!(self.port.parse::<u16>(), Ok(n) if n != 0 && n.to_string() == self.port) {
            return Err(invalid("Use a port from 1 to 65535."));
        }
        if self.socket.len() > 107
            || !self.socket.starts_with('/')
            || self.socket[1..]
                .split('/')
                .any(|part| !word(part) || matches!(part, "." | ".."))
        {
            return Err(invalid(
                "Use an absolute remote socket path without spaces or special characters.",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum EngineEndpoint {
    Ssh(SshProfile),
    UnixSocket(PathBuf),
}

impl EngineEndpoint {
    pub fn unix_socket(path: impl Into<PathBuf>) -> Self {
        Self::UnixSocket(path.into())
    }

    pub fn socket_path(&self) -> &Path {
        match self {
            Self::UnixSocket(path) => path,
            Self::Ssh(profile) => Path::new(&profile.socket),
        }
    }

    pub fn display(&self) -> String {
        match self {
            Self::UnixSocket(path) => path.display().to_string(),
            Self::Ssh(profile) => format!("SSH · {} · {}", profile.identity(), profile.socket),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ConnectionInfo {
    pub endpoint_display: String,
    pub engine_version: String,
    pub api_version: String,
    pub operating_system: Option<String>,
    pub architecture: Option<String>,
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
