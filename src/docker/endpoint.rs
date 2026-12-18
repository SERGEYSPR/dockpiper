use crate::domain::{EndpointSource, EngineEndpoint, GatewayError, GatewayErrorKind, SshProfile};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

// A stale theme must not invalidate the user's socket or auto-connect policy.
fn read_appearance<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Appearance, D::Error> {
    let value = <serde_json::Value as serde::Deserialize>::deserialize(input)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// User-local choices. An absent socket preserves discovery on every launch.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub socket: Option<PathBuf>,
    pub profiles: Vec<SshProfile>,
    pub selected_ssh: Option<usize>,
    pub auto_connect: bool,
    #[serde(deserialize_with = "read_appearance")]
    pub appearance: Appearance,
    pub shell: super::terminal::Shell,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            socket: None,
            profiles: Vec::new(),
            selected_ssh: None,
            auto_connect: true,
            appearance: Appearance::System,
            shell: super::terminal::Shell::default(),
        }
    }
}

const SETTINGS_PATH: &str = "dockpiper/settings.json";

impl Preferences {
    pub fn selected_profile(&self) -> Option<&SshProfile> {
        self.selected_ssh.and_then(|id| self.profiles.get(id))
    }

    fn validate(&self) -> std::io::Result<()> {
        if let Some(path) = &self.socket {
            local_socket(path).map_err(std::io::Error::other)?;
        }
        for profile in &self.profiles {
            profile.validate().map_err(std::io::Error::other)?;
        }
        if self.selected_ssh.is_some() && self.selected_profile().is_none() {
            return Err(std::io::Error::other("Missing SSH profile"));
        }
        Ok(())
    }

    pub fn endpoint(&self) -> EndpointSettings {
        EndpointSettings {
            configured_unix_socket: self.socket.clone(),
            // Never route an invalid selection through local discovery.
            ssh: self
                .selected_ssh
                .map(|i| self.profiles.get(i).cloned().unwrap_or_default()),
        }
    }

    pub fn path() -> Option<PathBuf> {
        let absolute = |key| {
            std::env::var_os(key)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        absolute("XDG_CONFIG_HOME")
            .or_else(|| absolute("HOME").map(|p| p.join(".config")))
            .map(|p| p.join(SETTINGS_PATH))
    }

    /// # Errors
    /// Malformed or unreadable preferences must never silently select another Engine.
    pub fn load(path: &Path) -> std::io::Result<Self> {
        let data = match std::fs::read(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                // Keep the selected Engine and auto-connect policy until the first Dockpiper save.
                if path.ends_with(SETTINGS_PATH)
                    && let Some(root) = path.ancestors().nth(2)
                {
                    return Self::load(&root.join("native-docker-desktop/settings.json"));
                }
                return Ok(Self::default());
            }
            result => result?,
        };
        let prefs: Self = serde_json::from_slice(&data)?;
        prefs.validate()?;
        Ok(prefs)
    }

    /// # Errors
    /// Keeps the previous file intact on write, sync or rename failure.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        self.validate()?;
        let dir = path
            .parent()
            .ok_or_else(|| std::io::Error::other("Missing settings directory"))?;
        std::fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut file, self)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod preference_tests {
    use super::{Appearance, Preferences};
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn dockpiper_reads_old_settings_until_first_save() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("native-docker-desktop/settings.json");
        let new = root.path().join("dockpiper/settings.json");
        let prefs = Preferences {
            socket: Some("/custom.sock".into()),
            auto_connect: false,
            ..Preferences::default()
        };
        assert_eq!(Preferences::load(&new).unwrap(), Preferences::default());
        prefs.save(&old).unwrap();
        assert_eq!(Preferences::load(&new).unwrap(), prefs);
        assert!(!new.exists());
        Preferences::default().save(&new).unwrap();
        assert_eq!(Preferences::load(&new).unwrap(), Preferences::default());
        assert_eq!(Preferences::load(&old).unwrap(), prefs);
        std::fs::write(&new, "broken").unwrap();
        assert!(Preferences::load(&new).is_err());
    }

    #[test]
    fn unknown_or_absent_appearance_preserves_connection() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("settings.json");
        for extra in ["", r#","appearance":"legacy""#, r#","appearance":false"#] {
            std::fs::write(
                &file,
                format!(r#"{{"socket":"/local.sock","auto_connect":false{extra}}}"#),
            )
            .unwrap();
            let prefs = Preferences::load(&file).unwrap();
            assert_eq!(prefs.appearance, Appearance::System);
            assert!(!prefs.auto_connect);
            assert_eq!(prefs.socket.unwrap(), std::path::Path::new("/local.sock"));
        }
    }

    #[test]
    fn private_atomic_restart_and_reset() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("app/settings.json");
        assert_eq!(Preferences::load(&file).unwrap(), Preferences::default());
        let mut prefs = Preferences {
            socket: Some("/local.sock".into()),
            auto_connect: false,
            appearance: Appearance::Dark,
            ..Preferences::default()
        };
        prefs.save(&file).unwrap();
        assert_eq!(Preferences::load(&file).unwrap(), prefs);
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o077, 0);
        prefs.socket = Some("tcp://host".into());
        assert!(prefs.save(&file).is_err());
        assert_eq!(
            Preferences::load(&file).unwrap().socket.unwrap().to_str(),
            Some("/local.sock")
        );
        prefs.socket = None;
        prefs.save(&file).unwrap();
        assert_eq!(Preferences::load(&file).unwrap(), prefs);
        assert!(prefs.save(file.parent().unwrap()).is_err());
        std::fs::write(&file, br#"{"socket":"ssh://host"}"#).unwrap();
        assert!(Preferences::load(&file).is_err());
    }
}

const SYSTEM_DOCKER_SOCKET: &str = "/var/run/docker.sock";

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EndpointSettings {
    pub configured_unix_socket: Option<PathBuf>,
    pub ssh: Option<SshProfile>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EndpointEnvironment {
    variables: BTreeMap<String, String>,
}

impl EndpointEnvironment {
    pub fn from_process() -> Self {
        Self {
            variables: ["DOCKER_HOST", "XDG_RUNTIME_DIR"]
                .into_iter()
                .filter_map(|key| {
                    std::env::var_os(key)
                        .map(|value| (key.to_owned(), value.into_string().unwrap_or_default()))
                })
                .collect(),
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
        path.try_exists().unwrap_or(true)
    }
}

/// Resolves the selected endpoint without connecting to it.
///
/// # Errors
///
/// Returns an error for unsupported endpoints and malformed socket paths.
/// It intentionally does not fall back in that case.
pub fn resolve_endpoint(
    settings: &EndpointSettings,
    environment: &EndpointEnvironment,
    probe: &dyn SocketProbe,
) -> Result<EngineEndpoint, GatewayError> {
    resolve_with_source(settings, environment, probe).1
}

pub(crate) fn resolve_with_source(
    settings: &EndpointSettings,
    environment: &EndpointEnvironment,
    probe: &dyn SocketProbe,
) -> (EndpointSource, Result<EngineEndpoint, GatewayError>) {
    if let Some(profile) = &settings.ssh {
        return (
            EndpointSource::Ssh,
            profile
                .validate()
                .map(|()| EngineEndpoint::Ssh(profile.clone())),
        );
    }
    if let Some(path) = &settings.configured_unix_socket {
        return (EndpointSource::Configured, local_socket(path));
    }
    if let Some(host) = environment.get("DOCKER_HOST") {
        let endpoint = host.strip_prefix("unix://").map_or_else(
            || {
                Err(GatewayError::new(
                    GatewayErrorKind::UnsupportedEndpoint,
                    "DOCKER_HOST must use a local unix:/// socket.",
                ))
            },
            |path| local_socket(Path::new(path)),
        );
        return (EndpointSource::Environment, endpoint);
    }
    if let Some(dir) = environment
        .get("XDG_RUNTIME_DIR")
        .filter(|dir| Path::new(dir).is_absolute())
    {
        let socket = Path::new(dir).join("docker.sock");
        if probe.exists(&socket) {
            return (EndpointSource::Rootless, local_socket(&socket));
        }
    }
    (
        EndpointSource::System,
        Ok(EngineEndpoint::unix_socket(SYSTEM_DOCKER_SOCKET)),
    )
}

fn local_socket(path: &Path) -> Result<EngineEndpoint, GatewayError> {
    if !path.is_absolute()
        || path.to_str().is_none_or(|value| {
            value.contains("://")
                || value.contains(['?', '#'])
                || value.chars().any(char::is_control)
        })
    {
        return Err(GatewayError::new(
            GatewayErrorKind::InvalidRequest,
            "Use an absolute local socket path without URL parameters.",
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
                ..EndpointSettings::default()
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

    #[test]
    fn source_follows_the_selected_socket_even_when_an_override_is_invalid() {
        use super::{SystemSocketProbe, resolve_with_source};
        use crate::domain::EndpointSource;
        let dir = tempfile::tempdir().unwrap();
        let runtime = dir.path().display().to_string();
        let socket = dir.path().join("docker.sock");
        let mut settings = EndpointSettings::default();
        let mut env = EndpointEnvironment::from_pairs([("XDG_RUNTIME_DIR".into(), runtime)]);
        let resolve = |settings: &EndpointSettings, env: &EndpointEnvironment| {
            resolve_with_source(settings, env, &SystemSocketProbe)
        };
        assert_eq!(
            resolve(&settings, &env),
            (
                EndpointSource::System,
                Ok(EngineEndpoint::unix_socket("/var/run/docker.sock"))
            )
        );
        let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        assert_eq!(
            resolve(&settings, &env),
            (
                EndpointSource::Rootless,
                Ok(EngineEndpoint::unix_socket(socket))
            )
        );
        env.variables
            .insert("DOCKER_HOST".into(), "unix:///env.sock".into());
        assert_eq!(
            resolve(&settings, &env),
            (
                EndpointSource::Environment,
                Ok(EngineEndpoint::unix_socket("/env.sock"))
            )
        );
        for host in [
            "tcp://secret@host",
            "unix://secret@host/path",
            "unix:///path?token=secret",
            "unix://",
        ] {
            env.variables.insert("DOCKER_HOST".into(), host.into());
            let (source, result) = resolve(&settings, &env);
            assert_eq!(source, EndpointSource::Environment);
            assert!(!result.unwrap_err().to_string().contains("secret"));
        }
        settings.configured_unix_socket = Some("/configured.sock".into());
        assert_eq!(
            resolve(&settings, &env),
            (
                EndpointSource::Configured,
                Ok(EngineEndpoint::unix_socket("/configured.sock"))
            )
        );
        settings.configured_unix_socket = Some("ssh://secret@host".into());
        assert!(resolve(&settings, &env).1.is_err());
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn profile() -> SshProfile {
        SshProfile {
            user: "operator".into(),
            host: "test.invalid".into(),
            ..SshProfile::default()
        }
    }

    #[test]
    fn ssh_choice_persists_privately_without_fallback() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("settings.json");
        let mut prefs = Preferences {
            profiles: vec![profile()],
            selected_ssh: Some(0),
            socket: Some("/local.sock".into()),
            ..Preferences::default()
        };
        prefs.save(&file).unwrap();
        assert_eq!(Preferences::load(&file).unwrap(), prefs);
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o077, 0);
        let resolve = |p: &Preferences| {
            resolve_with_source(
                &p.endpoint(),
                &EndpointEnvironment::default(),
                &SystemSocketProbe,
            )
        };
        assert_eq!(
            resolve(&prefs),
            (EndpointSource::Ssh, Ok(EngineEndpoint::Ssh(profile())))
        );
        prefs.selected_ssh = Some(2);
        assert!(prefs.save(&file).is_err());
        let (source, endpoint) = resolve(&prefs);
        assert_eq!(source, EndpointSource::Ssh);
        assert!(endpoint.is_err());
        std::fs::write(&file, br#"{"selected_ssh":0}"#).unwrap();
        assert!(Preferences::load(&file).is_err());
        prefs.selected_ssh = None;
        assert_eq!(resolve(&prefs).0, EndpointSource::Configured);
    }

    #[test]
    fn ssh_arguments_cannot_add_options_commands_or_forwards() {
        for host in [
            "-oProxyCommand=echo",
            "ssh://user:secret@host",
            "a@b",
            "host\narg",
            "a b",
            "a;cmd",
            "a:22",
            "%h",
        ] {
            let error = SshProfile {
                host: host.into(),
                ..profile()
            }
            .validate()
            .unwrap_err();
            assert!(!error.to_string().contains("secret"));
        }
        for socket in [
            "/tmp/%h",
            "relative",
            "/var/../x",
            "/tmp/x:localhost:22",
            "/tmp/a b",
            "/tmp/x\0",
            "/",
        ] {
            assert!(
                SshProfile {
                    socket: socket.into(),
                    ..profile()
                }
                .validate()
                .is_err()
            );
        }
        for port in ["0", "65536", "-1", "1:2", ""] {
            assert!(
                SshProfile {
                    port: port.into(),
                    ..profile()
                }
                .validate()
                .is_err()
            );
        }
        for user in ["-l", "user:secret", "a@b", "a b", ""] {
            assert!(
                SshProfile {
                    user: user.into(),
                    ..profile()
                }
                .validate()
                .is_err()
            );
        }
    }
}
