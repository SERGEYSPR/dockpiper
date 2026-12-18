//! Form inputs stay editable until checked against a single Engine snapshot.
//! Only a validated, immutable request can cross the create boundary.
use super::{
    ConnectionGeneration, ContainerId, GatewayError, ImageId, InventorySnapshot, NetworkId,
    ResourceFreshness,
};
use std::{collections::HashSet, fmt, fmt::Write, net::IpAddr, num::NonZeroU16};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Protocol {
    #[default]
    Tcp,
    Udp,
}

impl Protocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tcp => "tcp",
            Self::Udp => "udp",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PortDraft {
    pub host_ip: String,
    pub host_port: String,
    pub container_port: String,
    pub protocol: Protocol,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublishedPort {
    pub host_ip: IpAddr,
    pub host_port: NonZeroU16,
    pub container_port: NonZeroU16,
    pub protocol: Protocol,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MountKind {
    Bind,
    Volume,
}

#[derive(Clone, Debug)]
pub struct MountDraft {
    pub kind: MountKind,
    pub source: String,
    pub target: String,
    pub read_only: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RunNetwork {
    #[default]
    Bridge,
    None,
    Custom(NetworkId),
}

#[derive(Clone, Default)]
pub struct RunDraft {
    pub generation: ConnectionGeneration,
    pub image_id: Option<ImageId>,
    pub name: String,
    pub ports: Vec<PortDraft>,
    pub mounts: Vec<MountDraft>,
    pub environment: Vec<(String, String)>,
    pub network: RunNetwork,
    /// Exact argv override. Empty preserves the image default.
    pub command: Vec<String>,
    pub working_dir: String,
    pub read_only_root: bool,
}

#[derive(Clone)]
pub struct ValidatedRun {
    draft: RunDraft,
    image_id: ImageId,
    image_label: String,
    ports: Vec<PublishedPort>,
}

impl fmt::Debug for RunDraft {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunDraft").finish_non_exhaustive()
    }
}

impl fmt::Debug for ValidatedRun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ValidatedRun")
            .field("image_id", &self.image_id)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub enum RunRequest {
    Create(Box<ValidatedRun>),
    RetryStart(ContainerId),
}

#[derive(Clone, Debug)]
pub enum RunOutcome {
    CreateFailed(GatewayError),
    StartFailed {
        id: ContainerId,
        error: GatewayError,
    },
    Started(ContainerId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunField {
    Image,
    Name,
    Port(usize),
    Mount(usize),
    Environment(usize),
    Network,
    Advanced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct RunError {
    pub field: RunField,
    pub message: &'static str,
}

impl RunField {
    fn error(self, message: &'static str) -> RunError {
        RunError {
            field: self,
            message,
        }
    }
}

impl RunDraft {
    /// # Errors
    /// Returns the first invalid field, with zero-based row indices.
    pub fn validate(&self, snapshot: &InventorySnapshot) -> Result<ValidatedRun, RunError> {
        if self.generation != snapshot.generation
            || snapshot.images.freshness != ResourceFreshness::Fresh
        {
            return Err(RunField::Image.error("Refresh local images on this connection."));
        }
        let image = snapshot
            .images
            .values
            .iter()
            .find(|image| Some(&image.id) == self.image_id.as_ref())
            .ok_or_else(|| RunField::Image.error("Choose an available local image."))?;
        if !image
            .id
            .as_str()
            .strip_prefix("sha256:")
            .is_some_and(|digest| {
                digest.len() == 64
                    && digest
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            })
        {
            return Err(RunField::Image.error("Choose a local image with a full SHA-256 ID."));
        }
        let image_label = image
            .repository_tags
            .iter()
            .find(|tag| {
                tag.as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_alphanumeric)
                    && tag
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-/:".contains(&b))
            })
            .cloned()
            .unwrap_or_else(|| image.id.as_str().to_owned());
        if !valid_name(&self.name) {
            return Err(RunField::Name.error("Use at least two letters, digits, dots, underscores or hyphens. Start with a letter or digit."));
        }
        if snapshot.containers.freshness != ResourceFreshness::Fresh {
            return Err(RunField::Name.error("Refresh containers to check this name."));
        }
        if snapshot
            .containers
            .values
            .iter()
            .flat_map(|c| &c.names)
            .any(|name| name.trim_start_matches('/') == self.name)
        {
            return Err(RunField::Name.error("A container already uses this name."));
        }
        let ports = validate_ports(&self.ports)?;
        validate_mounts(&self.mounts, snapshot)?;
        validate_environment(&self.environment)?;
        match &self.network {
            RunNetwork::None if !ports.is_empty() => {
                return Err(RunField::Network.error("Remove published ports or enable networking."));
            }
            RunNetwork::Custom(id)
                if snapshot.networks.freshness != ResourceFreshness::Fresh
                    || !snapshot.networks.values.iter().any(|n| {
                        &n.id == id && n.driver.as_deref() == Some("bridge") && n.name != "bridge"
                    }) =>
            {
                return Err(
                    RunField::Network.error("Choose an available user-defined bridge network.")
                );
            }
            _ => {}
        }
        if !self.working_dir.is_empty() && self.working_dir != "/" && !valid_path(&self.working_dir)
        {
            return Err(RunField::Advanced
                .error("Use an absolute working directory without . or .. segments."));
        }
        if self.command.first().is_some_and(String::is_empty)
            || self.command.iter().any(|arg| arg.contains('\0'))
        {
            return Err(RunField::Advanced
                .error("Enter a nonempty first argument and omit NUL characters."));
        }
        Ok(ValidatedRun {
            draft: self.clone(),
            image_id: image.id.clone(),
            image_label,
            ports,
        })
    }
}

fn valid_name(value: &str) -> bool {
    value.len() >= 2
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

fn valid_path(path: &str) -> bool {
    path.starts_with('/')
        && !path.chars().any(char::is_control)
        && path
            .split('/')
            .skip(1)
            .all(|part| !matches!(part, "" | "." | ".."))
}

fn validate_ports(rows: &[PortDraft]) -> Result<Vec<PublishedPort>, RunError> {
    let parse_port = |value: &str| {
        value
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| value.parse::<NonZeroU16>().ok())
            .flatten()
    };
    let mut ports = Vec::<PublishedPort>::new();
    for (index, row) in rows.iter().enumerate() {
        let field = RunField::Port(index);
        let host_ip = row
            .host_ip
            .parse::<IpAddr>()
            .map_err(|_| field.error("Enter an IPv4 or IPv6 host address without brackets."))?
            .to_canonical();
        let host_port =
            parse_port(&row.host_port).ok_or_else(|| field.error("Host port must be 1–65535."))?;
        let container_port = parse_port(&row.container_port)
            .ok_or_else(|| field.error("Container port must be 1–65535."))?;
        if ports.iter().any(|p| {
            p.protocol == row.protocol
                && p.host_port == host_port
                && host_ip.is_ipv4() == p.host_ip.is_ipv4()
                && (host_ip == p.host_ip || host_ip.is_unspecified() || p.host_ip.is_unspecified())
        }) {
            return Err(
                field.error("This host address, port and protocol overlap another binding.")
            );
        }
        ports.push(PublishedPort {
            host_ip,
            host_port,
            container_port,
            protocol: row.protocol,
        });
    }
    Ok(ports)
}

fn validate_mounts(rows: &[MountDraft], snapshot: &InventorySnapshot) -> Result<(), RunError> {
    let mut targets = HashSet::new();
    for (index, row) in rows.iter().enumerate() {
        let field = RunField::Mount(index);
        if !valid_path(&row.target) || !targets.insert(&row.target) {
            return Err(field
                .error("Use a unique, absolute container path below / without . or .. segments."));
        }
        match row.kind {
            MountKind::Bind if !valid_path(&row.source) => {
                return Err(
                    field.error("Use an absolute host path below / without . or .. segments.")
                );
            }
            MountKind::Volume
                if !valid_name(&row.source)
                    || snapshot.volumes.freshness != ResourceFreshness::Fresh
                    || !snapshot
                        .volumes
                        .values
                        .iter()
                        .any(|v| v.name.as_str() == row.source) =>
            {
                return Err(field.error("Choose an existing local volume."));
            }
            _ => {}
        }
    }
    Ok(())
}

fn validate_environment(rows: &[(String, String)]) -> Result<(), RunError> {
    let mut keys = HashSet::new();
    for (index, (key, value)) in rows.iter().enumerate() {
        if key.is_empty()
            || key.as_bytes()[0].is_ascii_digit()
            || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || !keys.insert(key)
            || value.contains('\0')
        {
            return Err(RunField::Environment(index).error(
                "Use unique variable names like APP_KEY and values without NUL characters.",
            ));
        }
    }
    Ok(())
}

impl ValidatedRun {
    pub fn draft(&self) -> &RunDraft {
        &self.draft
    }
    pub fn image_id(&self) -> &ImageId {
        &self.image_id
    }
    pub fn ports(&self) -> &[PublishedPort] {
        &self.ports
    }

    /// Display only. Never pass this summary to a shell or the Engine.
    pub fn preview(&self) -> String {
        let draft = &self.draft;
        let mut line = format!("docker run -d --name {}", draft.name);
        for p in &self.ports {
            let socket = std::net::SocketAddr::new(p.host_ip, p.host_port.get());
            let _ = write!(line, " -p {socket}:{}", p.container_port);
            if p.protocol == Protocol::Udp {
                line.push_str("/udp");
            }
        }
        for m in &draft.mounts {
            let kind = match m.kind {
                MountKind::Bind => "bind",
                MountKind::Volume => "volume",
            };
            let _ = write!(line, " --mount type={kind},src=<redacted>,dst=<redacted>");
            if m.read_only {
                line.push_str(",readonly");
            }
        }
        for (key, _) in &draft.environment {
            let _ = write!(line, " -e {key}=<redacted>");
        }
        match &draft.network {
            RunNetwork::Bridge => {}
            RunNetwork::None => line.push_str(" --network none"),
            RunNetwork::Custom(id) => {
                let _ = write!(line, " --network {id}");
            }
        }
        if draft.read_only_root {
            line.push_str(" --read-only");
        }
        if !draft.working_dir.is_empty() {
            line.push_str(" --workdir <redacted>");
        }
        let _ = write!(line, " {}", self.image_label);
        if !draft.command.is_empty() {
            line.push_str(" <redacted>");
        }
        line
    }
}
