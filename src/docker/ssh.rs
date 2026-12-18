//! An individual OpenSSH process belongs to one negotiated gateway.
use crate::domain::{GatewayError, GatewayErrorKind, SshProfile};
use std::{
    os::unix::fs::{FileTypeExt, PermissionsExt},
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};

pub(super) struct Tunnel {
    child: Child,
    directory: tempfile::TempDir,
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn failed() -> GatewayError {
    GatewayError::new(
        GatewayErrorKind::DaemonUnavailable,
        "SSH connection failed. Check OpenSSH, the verified known_hosts entry, SSH agent, host and forwarding permissions.",
    )
}

impl Tunnel {
    pub fn path(&self) -> PathBuf {
        self.directory.path().join("engine.sock")
    }

    pub async fn open(profile: &SshProfile) -> Result<Self, GatewayError> {
        profile.validate()?;
        let home = std::env::var("HOME").map_err(|_| failed())?;
        // UserKnownHostsFile is parsed by OpenSSH as a list with token expansion.
        if !home.starts_with('/')
            || !home
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c))
        {
            return Err(failed());
        }
        let agent = std::env::var_os("SSH_AUTH_SOCK")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.metadata().is_ok_and(|m| m.file_type().is_socket()))
            .ok_or_else(|| {
                GatewayError::new(
                    GatewayErrorKind::PermissionDenied,
                    "Start an SSH agent with an authorized key first.",
                )
            })?;
        let directory = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .prefix("native-docker-")
            .tempdir_in("/tmp")
            .map_err(|_| failed())?;
        let local = directory.path().join("engine.sock");
        // On Linux setpriv also tears down ssh if the parent is killed.
        // No shell, inherited agent forwarding, config, default keys or remote command.
        let child = Command::new("/usr/bin/setpriv")
            .env_clear()
            .env("SSH_AUTH_SOCK", agent)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .args([
                "--pdeathsig=TERM",
                "/usr/bin/ssh",
                "-F",
                "/dev/null",
                "-NTax",
                "-oBatchMode=yes",
                "-oPreferredAuthentications=publickey",
                "-oIdentityFile=none",
                "-oStrictHostKeyChecking=yes",
                "-oGlobalKnownHostsFile=none",
                "-oUpdateHostKeys=no",
                "-oExitOnForwardFailure=yes",
                "-oConnectTimeout=8",
                "-oServerAliveInterval=15",
                "-oServerAliveCountMax=2",
            ])
            .arg(format!("-oUserKnownHostsFile={home}/.ssh/known_hosts"))
            .args(["-p", &profile.port, "-l", &profile.user, "-L"])
            .arg(format!("{}:{}", local.display(), profile.socket))
            .args(["--", &profile.host])
            .spawn()
            .map_err(|_| failed())?;
        let mut tunnel = Self { child, directory };
        tokio::time::timeout(Duration::from_secs(12), async {
            loop {
                if tunnel.child.try_wait().map_err(|_| failed())?.is_some() {
                    return Err(failed());
                }
                if local
                    .symlink_metadata()
                    .is_ok_and(|m| m.file_type().is_socket())
                {
                    return Ok(tunnel);
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .map_err(|_| failed())?
    }
}
