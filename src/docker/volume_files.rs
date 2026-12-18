//! One temporary reader per Files session. The Engine receives only the
//! bundled executable. Volume bytes travel only for a selected regular file.
mod protocol;

use crate::domain::{GatewayError, GatewayErrorKind, NewVolume, VolumeSummary};
use bollard::{
    Docker, body_full,
    container::LogOutput,
    models::{
        ContainerCreateBody, HostConfig, HostConfigLogConfig, Mount, MountType, MountVolumeOptions,
    },
    query_parameters::{
        AttachContainerOptionsBuilder, CreateContainerOptionsBuilder, CreateImageOptionsBuilder,
        InspectImageOptions, RemoveImageOptionsBuilder, StopContainerOptionsBuilder,
    },
};
use futures_util::StreamExt;
use tokio::{
    io::AsyncWriteExt,
    sync::{mpsc, oneshot},
};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Directory,
    File,
    Other,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: String,
    pub kind: Kind,
    pub mode: u32,
    pub modified: i64,
    pub size: u64,
}

pub enum Operation {
    List,
    Preview,
    Download(tokio::fs::File),
}

#[derive(Debug)]
pub enum Response {
    Directory { entries: Vec<Entry>, partial: bool },
    Text(String),
    Downloaded,
    Binary,
    TooLarge,
    Unavailable,
}

pub struct Request {
    pub path: String,
    pub operation: Operation,
    pub reply: oneshot::Sender<Response>,
}

pub type Requests = mpsc::Receiver<Request>;

const LABEL: &str = "io.github.native-docker-desktop.volume-reader";

fn failed() -> GatewayError {
    GatewayError::new(
        GatewayErrorKind::Unexpected,
        "Could not prepare the read-only helper. Check Docker access and refresh volumes.",
    )
}

pub(crate) fn cancelled() -> GatewayError {
    GatewayError::new(GatewayErrorKind::Cancelled, "Volume read canceled.")
}

async fn check(docker: &Docker, volume: &VolumeSummary) -> Result<(), GatewayError> {
    NewVolume::parse(volume.name.as_str())?;
    let actual = docker
        .inspect_volume(volume.name.as_str())
        .await
        .map_err(|_| failed())?;
    if actual.driver != "local"
        || !actual.options.is_empty()
        || volume.created_at.is_none()
        || &super::bollard::convert_volume(actual)? != volume
    {
        return Err(GatewayError::new(
            GatewayErrorKind::Conflict,
            "Volume changed or unsupported. Refresh and choose a local volume without driver options.",
        ));
    }
    Ok(())
}

fn full_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

async fn recover(docker: &Docker, name: &str) -> Option<String> {
    let helper = docker.inspect_container(name, None).await.ok()?;
    let id = helper.id?;
    (full_id(&id)
        && helper.name? == format!("/{name}")
        && helper.config?.labels?.get(LABEL)? == name)
        .then_some(id)
}

async fn import(docker: &Docker, name: &str) -> Result<String, GatewayError> {
    let binary = include_bytes!(concat!(env!("OUT_DIR"), "/volume-reader"));
    let mut layer = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_mode(0o555);
    header.set_size(binary.len() as u64);
    layer
        .append_data(&mut header, "reader", &binary[..])
        .map_err(|_| failed())?;
    let body = body_full(layer.into_inner().map_err(|_| failed())?.into());
    let options = CreateImageOptionsBuilder::default()
        .from_src("-")
        .changes(vec![format!("LABEL {LABEL}={name}")])
        .build();
    let mut stream = docker.create_image(Some(options), Some(body), None);
    while let Some(frame) = stream.next().await {
        if let Some(id) = frame.map_err(|_| failed())?.status
            && id.strip_prefix("sha256:").is_some_and(full_id)
        {
            return Ok(id);
        }
    }
    Err(failed())
}

fn helper(volume: &VolumeSummary, name: &str, image: &str) -> ContainerCreateBody {
    ContainerCreateBody {
        image: Some(image.to_owned()),
        entrypoint: Some(vec!["/reader".into()]),
        open_stdin: Some(true),
        stdin_once: Some(true),
        attach_stdin: Some(true),
        attach_stdout: Some(true),
        labels: Some([(LABEL.to_owned(), name.to_owned())].into()),
        host_config: Some(HostConfig {
            network_mode: Some("none".into()),
            readonly_rootfs: Some(true),
            cap_drop: Some(vec!["ALL".into()]),
            cap_add: Some(vec!["DAC_READ_SEARCH".into()]),
            security_opt: Some(vec!["no-new-privileges".into()]),
            log_config: Some(HostConfigLogConfig {
                typ: Some("none".into()),
                ..Default::default()
            }),
            mounts: Some(vec![Mount {
                typ: Some(MountType::VOLUME),
                source: Some(volume.name.as_str().to_owned()),
                target: Some("/volume".into()),
                read_only: Some(true),
                volume_options: Some(MountVolumeOptions {
                    no_copy: Some(true),
                    ..Default::default()
                }),
                ..Default::default()
            }]),
            ..Default::default()
        }),
        ..Default::default()
    }
}

async fn serve(
    docker: &Docker,
    id: &str,
    image: &str,
    volume: &VolumeSummary,
    requests: Requests,
    cancel: &CancellationToken,
) -> Result<(), GatewayError> {
    let inspected = docker
        .inspect_container(id, None)
        .await
        .map_err(|_| failed())?;
    let mounts = inspected.mounts.unwrap_or_default();
    if inspected.id.as_deref() != Some(id)
        || inspected.image.as_deref() != Some(image)
        || mounts.len() != 1
        || mounts[0].name.as_deref() != Some(volume.name.as_str())
        || mounts[0].typ.as_deref() != Some("volume")
        || mounts[0].destination.as_deref() != Some("/volume")
        || mounts[0].rw != Some(false)
    {
        return Err(failed());
    }
    check(docker, volume).await?;
    let options = AttachContainerOptionsBuilder::default()
        .stream(true)
        .stdin(true)
        .stdout(true)
        .build();
    let attach = docker
        .attach_container(id, Some(options))
        .await
        .map_err(|_| failed())?;
    // Cancellation must not race a start request against cleanup.
    if cancel.is_cancelled() {
        return Err(cancelled());
    }
    docker
        .start_container(id, None)
        .await
        .map_err(|_| failed())?;
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(cancelled()),
        result = transfer(docker, volume, requests, attach) => result,
    }
}

async fn transfer(
    docker: &Docker,
    volume: &VolumeSummary,
    mut requests: Requests,
    mut attach: bollard::container::AttachContainerResults,
) -> Result<(), GatewayError> {
    let mut output = tokio_util::io::StreamReader::new(attach.output.map(|frame| match frame {
        Ok(LogOutput::StdOut { message }) => Ok(message),
        _ => Err(std::io::Error::from(std::io::ErrorKind::InvalidData)),
    }));
    while let Some(request) = requests.recv().await {
        let Some(command) = protocol::command(&request.path, &request.operation) else {
            let _ = request.reply.send(Response::Unavailable);
            continue;
        };
        check(docker, volume).await?;
        attach
            .input
            .write_all(command.as_bytes())
            .await
            .map_err(|_| failed())?;
        let response = protocol::receive(&mut output, &request.path, request.operation)
            .await.map_err(|_| {
                GatewayError::new(
                    GatewayErrorKind::StreamInterrupted,
                    "Volume transfer interrupted. Check reader support and local disk space, then reopen Files.",
                )
            })?;
        let _ = request.reply.send(response);
    }
    Ok(())
}

async fn run(
    docker: &Docker,
    volume: &VolumeSummary,
    name: &str,
    image: &str,
    requests: Requests,
    cancel: &CancellationToken,
) -> Result<(), GatewayError> {
    check(docker, volume).await?;
    if cancel.is_cancelled() {
        return Err(cancelled());
    }
    let options = CreateContainerOptionsBuilder::default().name(name).build();
    let creation = docker
        .create_container(Some(options), helper(volume, name, image))
        .await;
    let (id, result) = if let Some(created) = creation.ok().filter(|c| full_id(&c.id)) {
        let result = serve(docker, &created.id, image, volume, requests, cancel).await;
        (created.id, result)
    } else {
        let id = recover(docker, name).await.ok_or_else(failed)?;
        (id, Err(failed()))
    };
    let stop = StopContainerOptionsBuilder::default().t(2).build();
    let _ = docker.stop_container(&id, Some(stop)).await;
    docker.remove_container(&id, None).await.map_err(|_| {
        GatewayError::new(
            GatewayErrorKind::Unexpected,
            format!("Could not confirm reader cleanup. Check container {id}."),
        )
    })?;
    result
}

pub(super) async fn read(
    docker: &Docker,
    volume: &VolumeSummary,
    requests: Requests,
    cancel: &CancellationToken,
) -> Result<(), GatewayError> {
    check(docker, volume).await?;
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| failed())?;
    let name = format!("wr-reader-{:032x}", u128::from_be_bytes(random));
    if cancel.is_cancelled() {
        return Err(cancelled());
    }
    // Always await resource creation and cleanup, including during cancellation.
    let image = import(docker, &name).await?;
    let details = docker
        .inspect_image(&image, None::<InspectImageOptions>)
        .await
        .map_err(|_| failed())?;
    if details.id.as_deref() != Some(&image)
        || details
            .config
            .and_then(|config| config.labels)
            .as_ref()
            .and_then(|labels| labels.get(LABEL))
            != Some(&name)
    {
        return Err(failed());
    }
    let result = run(docker, volume, &name, &image, requests, cancel).await;
    let options = RemoveImageOptionsBuilder::default()
        .force(false)
        .noprune(true)
        .build();
    docker
        .remove_image(&image, Some(options), None)
        .await
        .map_err(|_| {
            GatewayError::new(
                GatewayErrorKind::Unexpected,
                format!("Could not confirm reader cleanup. Check {name} and image {image}."),
            )
        })?;
    result
}
