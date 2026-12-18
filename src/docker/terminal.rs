//! An exec owns its transport and queues. No transcript passes through app
//! messages, logging, a host shell, or an inventory observer.
use crate::domain::ContainerId;
use bollard::{Docker, exec::ResizeExecOptions, models::ExecConfig};
use hyper_util::rt::TokioIo;
use std::{path::Path, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{mpsc, watch},
    time::timeout,
};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum Shell {
    #[default]
    #[serde(rename = "/bin/sh")]
    Sh,
    #[serde(rename = "/bin/bash")]
    Bash,
}

impl Shell {
    pub fn path(self) -> &'static str {
        match self {
            Self::Sh => "/bin/sh",
            Self::Bash => "/bin/bash",
        }
    }
}

pub type Size = (u16, u16);
pub enum Event {
    Ready,
    Output(Vec<u8>),
    Exited(i64),
    Unavailable,
}

pub struct Session {
    pub shell: Shell,
    pub size: watch::Receiver<Size>,
    pub input: mpsc::Receiver<Vec<u8>>,
    pub events: mpsc::Sender<Event>,
    pub cancel: CancellationToken,
}

fn valid_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|c| c.is_ascii_hexdigit())
}

fn config(shell: Shell, (rows, cols): Size) -> ExecConfig {
    ExecConfig {
        cmd: Some(vec![shell.path().into()]),
        console_size: Some(vec![usize::from(rows), usize::from(cols)]),
        attach_stdin: Some(true),
        attach_stdout: Some(true),
        attach_stderr: Some(true),
        tty: Some(true),
        privileged: Some(false),
        ..Default::default()
    }
}

// TTY bytes are unframed. Bollard's multiplexed log decoder treats a
// leading NUL as a frame length and can log trailing data on EOF.
async fn attach(
    socket: &Path,
    docker: &Docker,
    id: &str,
) -> Option<TokioIo<hyper::upgrade::Upgraded>> {
    let stream = tokio::net::UnixStream::connect(socket).await.ok()?;
    let (mut client, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .ok()?;
    tokio::spawn(connection.with_upgrades());
    let request = hyper::Request::post(format!("/v{}/exec/{id}/start", docker.client_version()))
        .header("Host", "localhost")
        .header("Connection", "Upgrade")
        .header("Upgrade", "tcp")
        .header("Content-Type", "application/json")
        .body(http_body_util::Full::new(hyper::body::Bytes::from_static(
            br#"{"Detach":false,"Tty":true}"#,
        )))
        .ok()?;
    let response = client.send_request(request).await.ok()?;
    if response.status() != hyper::StatusCode::SWITCHING_PROTOCOLS {
        return None;
    }
    Some(TokioIo::new(hyper::upgrade::on(response).await.ok()?))
}

async fn create(docker: &Docker, target: &ContainerId, shell: Shell, size: Size) -> Option<String> {
    if !valid_id(target.as_str()) {
        return None;
    }
    let container = docker.inspect_container(target.as_str(), None).await.ok()?;
    let state = container.state?;
    if container.id.as_deref() != Some(target.as_str())
        || state.running != Some(true)
        || state.paused == Some(true)
        || state.restarting == Some(true)
        || state.dead == Some(true)
    {
        return None;
    }
    let id = docker
        .create_exec(target.as_str(), config(shell, size))
        .await
        .ok()?
        .id;
    if !valid_id(&id) {
        return None;
    }
    let exec = docker.inspect_exec(&id).await.ok()?;
    verified_binding(&exec, &id, target).then_some(id)
}

fn verified_binding(
    exec: &bollard::models::ExecInspectResponse,
    id: &str,
    target: &ContainerId,
) -> bool {
    exec.id.as_deref() == Some(id)
        && exec.container_id.as_deref() == Some(target.as_str())
        && exec.running == Some(false)
}

async fn resize(docker: &Docker, id: &str, (height, width): Size) -> Option<()> {
    docker
        .resize_exec(id, ResizeExecOptions { height, width })
        .await
        .ok()
}

pub(super) async fn run(
    socket: &Path,
    docker: &Docker,
    target: &ContainerId,
    mut session: Session,
) -> Option<i64> {
    let cancel = session.cancel.clone();
    let size = *session.size.borrow_and_update();
    let id = tokio::select! {
        biased;
        ()=cancel.cancelled()=>return None,
        id=create(docker,target,session.shell,size)=>id?,
    };
    if cancel.is_cancelled() {
        return None;
    }
    let mut tty = timeout(Duration::from_secs(8), attach(socket, docker, &id))
        .await
        .ok()??;
    let transfer = async {
        resize(docker, &id, size).await?;
        session.events.send(Event::Ready).await.ok()?;
        let mut bytes = [0; 8192];
        loop {
            tokio::select! {
                input=session.input.recv()=>tty.write_all(&input?).await.ok()?,
                change=session.size.changed()=>{
                    change.ok()?;
                    let next=*session.size.borrow_and_update();
                    resize(docker,&id,next).await?;
                }
                read=tty.read(&mut bytes)=>{
                    let count=read.ok()?;
                    if count==0 {break;}
                    session.events.send(Event::Output(bytes[..count].to_vec())).await.ok()?;
                }
            }
        }
        let status = docker.inspect_exec(&id).await.ok()?;
        if status.running != Some(false) || status.container_id.as_deref() != Some(target.as_str())
        {
            return None;
        }
        status.exit_code
    };
    let result = tokio::select! {
        biased;
        ()=cancel.cancelled()=>None,
        result=transfer=>result,
    };
    if result.is_none() {
        // Interrupt a foreground command, discard partial lines, then EOF.
        let _ = timeout(Duration::from_millis(350), async {
            tty.write_all(b"\x03").await?;
            tokio::time::sleep(Duration::from_millis(60)).await;
            tty.write_all(b"\x04").await?;
            tty.shutdown().await
        })
        .await;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_other_container_or_reused_exec() {
        let target = ContainerId::new("a".repeat(64)).unwrap();
        let id = "e".repeat(64);
        let mut exec = bollard::models::ExecInspectResponse {
            id: Some(id.clone()),
            container_id: Some(target.to_string()),
            running: Some(false),
            ..Default::default()
        };
        assert!(verified_binding(&exec, &id, &target));
        assert!(!verified_binding(&exec, &"f".repeat(64), &target));
        assert!(!verified_binding(
            &exec,
            &id,
            &ContainerId::new("b".repeat(64)).unwrap()
        ));
        exec.running = Some(true);
        assert!(!verified_binding(&exec, &id, &target));
    }

    #[test]
    fn only_fixed_shell_with_container_identity() {
        for shell in [Shell::Sh, Shell::Bash] {
            let options = config(shell, (25, 80));
            assert_eq!(options.cmd, Some(vec![shell.path().into()]));
            assert_eq!(options.privileged, Some(false));
            assert!(options.user.is_none());
            assert_eq!(options.console_size, Some(vec![25, 80]));
            assert_eq!(options.tty, Some(true));
        }
        assert!(serde_json::from_str::<Shell>(r#""sh -c whoami""#).is_err());
        assert!(!valid_id("name"));
        assert!(!valid_id(&"/".repeat(64)));
    }
}
