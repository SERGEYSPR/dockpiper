use super::archive::{Snapshot, download};
use crate::domain::{GatewayError, GatewayErrorKind, NewVolume, VolumeSummary};
use bollard::{
    Docker,
    models::{ContainerCreateBody, HostConfig, Mount, MountType, MountVolumeOptions},
    query_parameters::{CreateContainerOptionsBuilder, InspectImageOptions},
};
use tokio_util::sync::CancellationToken;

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

async fn image(docker: &Docker) -> Result<String, GatewayError> {
    let mut images = docker
        .list_images(None::<bollard::query_parameters::ListImagesOptions>)
        .await
        .map_err(|_| failed())?;
    images.sort_by_key(|i| i.size);
    for image in images.into_iter().take(32) {
        let Ok(details) = docker
            .inspect_image(&image.id, None::<InspectImageOptions>)
            .await
        else {
            continue;
        };
        if details.id.as_ref() == Some(&image.id)
            && details
                .config
                .is_some_and(|c| c.volumes.is_none_or(|v| v.is_empty()))
        {
            return Ok(image.id);
        }
    }
    Err(GatewayError::new(
        GatewayErrorKind::NotFound,
        "A local image without declared volumes is required. No image was downloaded.",
    ))
}

fn helper(volume: &VolumeSummary, name: &str, image: String) -> ContainerCreateBody {
    ContainerCreateBody {
        image: Some(image),
        entrypoint: Some(vec![format!("/{name}-disabled")]),
        working_dir: Some("/".into()),
        labels: Some([(LABEL.to_owned(), name.to_owned())].into()),
        host_config: Some(HostConfig {
            network_mode: Some("none".into()),
            readonly_rootfs: Some(true),
            mounts: Some(vec![Mount {
                typ: Some(MountType::VOLUME),
                source: Some(volume.name.as_str().to_owned()),
                target: Some(format!("/{name}")),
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

async fn snapshot(
    docker: &Docker,
    id: &str,
    name: &str,
    volume: &VolumeSummary,
) -> Result<Snapshot, GatewayError> {
    let inspected = docker
        .inspect_container(id, None)
        .await
        .map_err(|_| failed())?;
    let path = format!("/{name}");
    let mounts = inspected.mounts.unwrap_or_default();
    if inspected.id.as_deref() != Some(id)
        || mounts.len() != 1
        || mounts[0].name.as_deref() != Some(volume.name.as_str())
        || mounts[0].typ.as_deref() != Some("volume")
        || mounts[0].destination.as_deref() != Some(&path)
        || mounts[0].rw != Some(false)
    {
        return Err(failed());
    }
    check(docker, volume).await?;
    let bytes = download(docker, id, &path).await?;
    Snapshot::parse(&bytes, name)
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

pub(super) async fn read(
    docker: &Docker,
    volume: &VolumeSummary,
    cancel: &CancellationToken,
) -> Result<Snapshot, GatewayError> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| failed())?;
    let name = format!("wr-reader-{:032x}", u128::from_be_bytes(random));
    let image = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(cancelled()),
        result = async {
            let image = image(docker).await?;
            check(docker, volume).await?;
            Ok::<_, GatewayError>(image)
        } => result?,
    };
    if cancel.is_cancelled() {
        return Err(cancelled());
    }
    // Never start the container. Do not interrupt creation or cleanup on cancellation.
    let options = CreateContainerOptionsBuilder::default().name(&name).build();
    let creation = docker
        .create_container(Some(options), helper(volume, &name, image))
        .await;
    let (id, result) = if let Some(created) = creation.ok().filter(|c| full_id(&c.id)) {
        let result = tokio::select! {
            biased;
            () = cancel.cancelled() => Err(cancelled()),
            result = snapshot(docker, &created.id, &name, volume) => result,
        };
        (created.id, result)
    } else {
        let Some(id) = recover(docker, &name).await else {
            return Err(GatewayError::new(
                GatewayErrorKind::Unexpected,
                format!("Creation failed. Check Containers for {name}."),
            ));
        };
        (id, Err(failed()))
    };
    // Default removal is non-forced, with volume deletion disabled.
    docker.remove_container(&id, None).await.map_err(|_| {
        GatewayError::new(
            GatewayErrorKind::Unexpected,
            format!("Could not confirm helper cleanup. Check container {id}."),
        )
    })?;
    result
}
