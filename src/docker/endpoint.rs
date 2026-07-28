use crate::domain::{EngineEndpoint, GatewayError, GatewayErrorKind};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const SYSTEM_DOCKER_SOCKET: &str = "/var/run/docker.sock";

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EndpointSettings {
    pub configured_unix_socket: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EndpointEnvironment {
    variables: BTreeMap<String, String>,
}

impl EndpointEnvironment {
    pub fn from_process() -> Self {
        Self {
            variables: std::env::vars().collect(),
        }
    }

    pub fn from_pairs(pairs: impl IntoIterator<Item = (String, String)>) -> Self {
        Self {
            variables: pairs.into_iter().collect(),
        }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.variables.get(key).map(String::as_str)
    }
}

pub trait SocketProbe: Send + Sync {
    fn exists(&self, path: &Path) -> bool;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemSocketProbe;

impl SocketProbe for SystemSocketProbe {
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }
}

/// Resolves the one supported local endpoint without connecting to it.
///
/// # Errors
///
/// Returns an error when `DOCKER_HOST` is non-Unix or names an empty socket.
/// It intentionally does not fall back in that case.
pub fn resolve_endpoint(
    settings: &EndpointSettings,
    environment: &EndpointEnvironment,
    probe: &dyn SocketProbe,
) -> Result<EngineEndpoint, GatewayError> {
    if let Some(path) = &settings.configured_unix_socket {
        return Ok(EngineEndpoint::unix_socket(path));
    }

    if let Some(docker_host) = environment.get("DOCKER_HOST") {
        return parse_docker_host(docker_host);
    }

    if let Some(runtime_dir) = environment.get("XDG_RUNTIME_DIR") {
        let rootless_socket = Path::new(runtime_dir).join("docker.sock");
        if probe.exists(&rootless_socket) {
            return Ok(EngineEndpoint::unix_socket(rootless_socket));
        }
    }

    Ok(EngineEndpoint::unix_socket(SYSTEM_DOCKER_SOCKET))
}

fn parse_docker_host(value: &str) -> Result<EngineEndpoint, GatewayError> {
    let Some(path) = value.strip_prefix("unix://") else {
        return Err(GatewayError::new(
            GatewayErrorKind::UnsupportedEndpoint,
            "The configured Docker endpoint is not a local Unix socket.",
        ));
    };

    if path.is_empty() {
        return Err(GatewayError::new(
            GatewayErrorKind::InvalidRequest,
            "The configured Docker Unix socket path is empty.",
        ));
    }

    Ok(EngineEndpoint::unix_socket(path))
}

#[cfg(test)]
mod tests {
    use super::{EndpointEnvironment, EndpointSettings, SocketProbe, resolve_endpoint};
    use crate::domain::{EngineEndpoint, GatewayErrorKind};
    use std::{collections::BTreeSet, path::Path};

    struct FakeProbe(BTreeSet<String>);

    impl SocketProbe for FakeProbe {
        fn exists(&self, path: &Path) -> bool {
            self.0.contains(&path.display().to_string())
        }
    }

    #[test]
    fn explicit_endpoint_has_highest_precedence() {
        let endpoint = resolve_endpoint(
            &EndpointSettings {
                configured_unix_socket: Some("/configured.sock".into()),
            },
            &EndpointEnvironment::from_pairs([("DOCKER_HOST".into(), "unix:///env.sock".into())]),
            &FakeProbe(BTreeSet::new()),
        )
        .expect("endpoint");

        assert_eq!(endpoint, EngineEndpoint::unix_socket("/configured.sock"));
    }

    #[test]
    fn rootless_socket_precedes_system_socket() {
        let endpoint = resolve_endpoint(
            &EndpointSettings::default(),
            &EndpointEnvironment::from_pairs([("XDG_RUNTIME_DIR".into(), "/run/user/1000".into())]),
            &FakeProbe(BTreeSet::from(["/run/user/1000/docker.sock".into()])),
        )
        .expect("endpoint");

        assert_eq!(
            endpoint,
            EngineEndpoint::unix_socket("/run/user/1000/docker.sock")
        );
    }

    #[test]
    fn unsupported_docker_host_never_falls_back() {
        let result = resolve_endpoint(
            &EndpointSettings::default(),
            &EndpointEnvironment::from_pairs([("DOCKER_HOST".into(), "ssh://host".into())]),
            &FakeProbe(BTreeSet::new()),
        );

        assert_eq!(
            result.expect_err("must reject").kind,
            GatewayErrorKind::UnsupportedEndpoint
        );
    }
}
