use crate::{
    docker::{
        ConnectedGateway, ContainerLogStream, ContainerStatsStream, DockerEventStream,
        DockerGateway, DockerGatewayFactory,
    },
    domain::{
        ConnectionInfo, ContainerDetailState, ContainerDetails, ContainerId, ContainerMount,
        ContainerMountSummary, ContainerNetwork, ContainerState, ContainerStatsSample,
        ContainerSummary, DockerEvent, DockerEventAction, EngineEndpoint, EnvironmentEntry,
        EventCursor, GatewayError, GatewayErrorKind, ImageDetails, ImageId, ImageRemovalRecord,
        ImageSummary, LogChannel, LogRecord, NetworkAttachment, NetworkEndpoint, NetworkId,
        NetworkRange, NetworkSummary, PortBinding, ResourceCategoryKind, VolumeDetails, VolumeName,
        VolumeSummary,
    },
};
use async_trait::async_trait;
use bollard::{
    API_DEFAULT_VERSION, Docker,
    errors::Error as BollardError,
    query_parameters::{
        EventsOptionsBuilder, InspectImageOptions, ListContainersOptionsBuilder,
        LogsOptionsBuilder, RemoveContainerOptionsBuilder, RemoveImageOptionsBuilder,
        RemoveVolumeOptionsBuilder, StatsOptionsBuilder,
    },
};
use futures_util::StreamExt;
use std::{collections::BTreeMap, sync::Arc, time::Duration};

const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Debug)]
pub struct BollardGatewayFactory {
    request_timeout: Duration,
}

impl Default for BollardGatewayFactory {
    fn default() -> Self {
        Self {
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
        }
    }
}

impl BollardGatewayFactory {
    pub fn with_request_timeout(request_timeout: Duration) -> Self {
        Self { request_timeout }
    }
}

struct BollardGateway {
    socket: std::path::PathBuf,
    tunnel: Option<super::ssh::Tunnel>,
    docker: Docker,
    request_timeout: Duration,
}

#[async_trait]
impl DockerGatewayFactory for BollardGatewayFactory {
    async fn connect(&self, endpoint: &EngineEndpoint) -> Result<ConnectedGateway, GatewayError> {
        let tunnel = match endpoint {
            EngineEndpoint::Ssh(profile) => Some(super::ssh::Tunnel::open(profile).await?),
            EngineEndpoint::UnixSocket(_) => None,
        };
        let socket = tunnel.as_ref().map_or_else(
            || endpoint.socket_path().to_owned(),
            super::ssh::Tunnel::path,
        );
        let path = socket.to_str().ok_or_else(|| {
            GatewayError::new(
                GatewayErrorKind::InvalidRequest,
                "The configured Docker socket path is not valid UTF-8.",
            )
        })?;
        // Bollard uses Path::exists, which also returns false for inaccessible directories.
        if let Err(err) = socket.try_exists() {
            return Err(map_bollard_error(&BollardError::IOError { err }));
        }
        let timeout_seconds = self.request_timeout.as_secs().max(1);
        let docker = Docker::connect_with_unix(path, timeout_seconds, API_DEFAULT_VERSION)
            .map_err(|error| map_bollard_error(&error))?;
        let docker = within_timeout(self.request_timeout, docker.negotiate_version()).await?;
        within_timeout(self.request_timeout, docker.ping()).await?;
        let version = within_timeout(self.request_timeout, docker.version()).await?;

        let info = ConnectionInfo {
            endpoint_display: endpoint.display(),
            engine_version: version.version.unwrap_or_else(|| "unknown".to_owned()),
            api_version: version.api_version.unwrap_or_else(|| "unknown".to_owned()),
            operating_system: version.os,
            architecture: version.arch,
            rootless_hint: None,
        };

        Ok(ConnectedGateway {
            info,
            gateway: Arc::new(BollardGateway {
                socket,
                tunnel,
                docker,
                request_timeout: self.request_timeout,
            }),
        })
    }
}

fn transfer_failed() -> GatewayError {
    GatewayError::new(
        GatewayErrorKind::StreamInterrupted,
        "Registry transfer failed. Check access and registry availability.",
    )
}

fn registry_error(error: &BollardError) -> GatewayError {
    use super::registry::{denied, missing};
    let text = match error {
        BollardError::DockerResponseServerError {
            status_code: 401 | 403,
            ..
        } => return denied(),
        BollardError::DockerResponseServerError {
            status_code: 404, ..
        } => return missing(),
        BollardError::DockerResponseServerError { message, .. } => message,
        BollardError::DockerStreamError { error } => error,
        _ => return transfer_failed(),
    }
    .to_ascii_lowercase();
    if text.contains("unauthorized")
        || text.contains("denied")
        || text.contains("authentication required")
    {
        denied()
    } else if text.contains("manifest unknown") || text.contains("not found") {
        missing()
    } else {
        transfer_failed()
    }
}

impl BollardGateway {
    fn require_local_registry(&self) -> Result<(), GatewayError> {
        if self.tunnel.is_some() {
            return Err(GatewayError::new(
                GatewayErrorKind::UnsupportedEndpoint,
                "Loopback registry transfers require a local Engine.",
            ));
        }
        Ok(())
    }

    async fn ensure_tag_free(&self, exact: &str) -> Result<(), GatewayError> {
        match self
            .docker
            .inspect_image(exact, None::<InspectImageOptions>)
            .await
        {
            Err(BollardError::DockerResponseServerError {
                status_code: 404, ..
            }) => Ok(()),
            Ok(_) => Err(GatewayError::new(
                GatewayErrorKind::Conflict,
                "That tag already exists locally. No change submitted.",
            )),
            Err(_) => Err(GatewayError::new(
                GatewayErrorKind::Unexpected,
                "Could not check the local tag. No change submitted.",
            )),
        }
    }
}

#[async_trait]
impl DockerGateway for BollardGateway {
    async fn disk_usage(&self) -> Result<crate::domain::DiskUsage, GatewayError> {
        let options = bollard::query_parameters::DataUsageOptionsBuilder::new()
            .verbose(true)
            .build();
        let response = within_timeout(self.request_timeout, self.docker.df(Some(options))).await?;
        let usage = normalize_usage(response);
        if usage == crate::domain::DiskUsage::default() {
            return Err(GatewayError::new(
                GatewayErrorKind::IncompatibleApi,
                "The Engine did not return usable disk measurements.",
            ));
        }
        Ok(usage)
    }

    async fn list_containers(&self) -> Result<Vec<ContainerSummary>, GatewayError> {
        let options = ListContainersOptionsBuilder::default().all(true).build();
        let containers = within_timeout(
            self.request_timeout,
            self.docker.list_containers(Some(options)),
        )
        .await?;
        containers.into_iter().map(convert_container).collect()
    }

    async fn list_images(&self) -> Result<Vec<ImageSummary>, GatewayError> {
        let images = within_timeout(
            self.request_timeout,
            self.docker
                .list_images(None::<bollard::query_parameters::ListImagesOptions>),
        )
        .await?;
        images.into_iter().map(convert_image).collect()
    }

    async fn list_volumes(&self) -> Result<Vec<VolumeSummary>, GatewayError> {
        let response = within_timeout(
            self.request_timeout,
            self.docker
                .list_volumes(None::<bollard::query_parameters::ListVolumesOptions>),
        )
        .await?;
        response
            .volumes
            .unwrap_or_default()
            .into_iter()
            .map(convert_volume)
            .collect()
    }

    async fn list_networks(&self) -> Result<Vec<NetworkSummary>, GatewayError> {
        let networks =
            within_timeout(self.request_timeout, self.docker.list_networks(None)).await?;
        networks.into_iter().map(convert_network).collect()
    }

    async fn inspect_image(&self, image_id: &ImageId) -> Result<ImageDetails, GatewayError> {
        let inspected = within_timeout(
            self.request_timeout,
            self.docker
                .inspect_image(image_id.as_str(), None::<InspectImageOptions>),
        )
        .await?;
        convert_inspected_image(inspected)
    }

    async fn tag_image(
        &self,
        id: &ImageId,
        target: &super::registry::LocalTag,
    ) -> Result<(), GatewayError> {
        if self.inspect_image(id).await?.image_id != *id {
            return Err(GatewayError::new(
                GatewayErrorKind::Conflict,
                "Source image changed. Review it again.",
            ));
        }
        let options = bollard::query_parameters::TagImageOptionsBuilder::new()
            .repo(&target.repository)
            .tag(&target.tag)
            .build();
        let exact = target.exact();
        self.ensure_tag_free(&exact).await?;
        within_timeout(
            self.request_timeout,
            self.docker.tag_image(id.as_str(), Some(options)),
        )
        .await
        .map_err(|error| {
            GatewayError::new(
                error.kind,
                "Tag request failed. Check local images before trying again.",
            )
        })?;
        let verified = self
            .docker
            .inspect_image(&exact, None::<InspectImageOptions>)
            .await
            .ok()
            .and_then(|img| img.id);
        if verified.as_deref() != Some(id.as_str()) {
            return Err(GatewayError::new(
                GatewayErrorKind::Unexpected,
                "Tag request completed but the destination ID could not be verified.",
            ));
        }
        Ok(())
    }

    async fn build_image(
        &self,
        request: super::build::Request,
        output: tokio::sync::mpsc::Sender<crate::docker::build::Output>,
    ) -> Result<ImageId, GatewayError> {
        use super::build::Output;
        use bollard::query_parameters::{BuildImageOptionsBuilder, BuilderVersion};

        let options = BuildImageOptionsBuilder::new()
            .dockerfile("Dockerfile")
            .t(&request.tag)
            .platform(&request.platform)
            .version(BuilderVersion::BuilderV1)
            .rm(true)
            .forcerm(true)
            .networkmode("none")
            .build();
        let mut stream = self.docker.build_image(
            options,
            None,
            Some(bollard::body_full(request.archive.into())),
        );
        let mut id = None;
        let mut remaining = Some(crate::domain::builds::MAX_OUTPUT);
        while let Some(item) = stream.next().await {
            let item = match item {
                Ok(item) => item,
                Err(BollardError::DockerStreamError { error }) => {
                    if let Some(limit) = remaining {
                        let _ = output
                            .send(if error.len() <= limit {
                                Output::Text(error)
                            } else {
                                Output::Truncated
                            })
                            .await;
                    }
                    return Err(GatewayError::new(
                        GatewayErrorKind::InvalidRequest,
                        "The Engine reported a build failure.",
                    ));
                }
                Err(_) => {
                    return Err(GatewayError::new(
                        GatewayErrorKind::StreamInterrupted,
                        "Classic builder unavailable or stream interrupted. Check local images.",
                    ));
                }
            };
            if let (Some(text), Some(limit)) = (item.stream.filter(|s| !s.is_empty()), remaining) {
                remaining = limit.checked_sub(text.len());
                let _ = output
                    .send(if remaining.is_some() {
                        Output::Text(text)
                    } else {
                        Output::Truncated
                    })
                    .await;
            }
            if let Some(aux) = item.aux {
                id = aux.id.and_then(ImageId::new);
            }
        }
        let id = id.ok_or_else(|| {
            GatewayError::new(
                GatewayErrorKind::Unexpected,
                "Engine returned no image ID. Check local images.",
            )
        })?;
        let image = self.inspect_image(&id).await?;
        if image.image_id != id
            || image
                .operating_system
                .zip(image.architecture)
                .is_none_or(|(os, arch)| format!("{os}/{arch}") != request.platform)
        {
            return Err(GatewayError::new(
                GatewayErrorKind::Unexpected,
                "Image platform or identity could not be verified.",
            ));
        }
        Ok(id)
    }
    async fn push_image(
        &self,
        source: &ImageId,
        target: &super::registry::RegistryReference,
        progress: tokio::sync::watch::Sender<String>,
    ) -> Result<String, GatewayError> {
        self.require_local_registry()?;
        progress.send_replace("Checking the registry destination…".into());
        if target.manifest().await?.is_some() {
            return Err(GatewayError::new(
                GatewayErrorKind::Conflict,
                "The registry tag is occupied. No upload submitted.",
            ));
        }
        let local = self
            .docker
            .inspect_image(&target.exact(), None::<InspectImageOptions>)
            .await
            .ok()
            .and_then(|image| image.id);
        if local.as_deref() != Some(source.as_str()) {
            return Err(GatewayError::new(
                GatewayErrorKind::Conflict,
                "Could not confirm the tag on the reviewed image. No upload submitted.",
            ));
        }
        let options = bollard::query_parameters::PushImageOptionsBuilder::new()
            .tag(target.tag())
            .build();
        let mut stream = self
            .docker
            .push_image(target.repository(), Some(options), None);
        progress.send_replace("Uploading image…".into());
        while let Some(item) = stream.next().await {
            let item = item.map_err(|error| registry_error(&error))?;
            if item.error_detail.is_some() {
                return Err(transfer_failed());
            }
            let stage = match item.status.as_deref() {
                Some("Pushing") => "Uploading layer",
                Some("Pushed" | "Layer already exists") => "Layer ready",
                _ => "Pushing image",
            };
            let bytes = item.progress_detail.and_then(|p| p.current.zip(p.total));
            progress.send_replace(bytes.map_or_else(
                || format!("{stage}…"),
                |(done, total)| format!("{stage} · {done} / {total} bytes"),
            ));
        }
        progress.send_replace("Verifying the registry manifest…".into());
        match target.manifest().await? {
            Some((digest, config)) if config == source.as_str() => Ok(digest),
            _ => Err(GatewayError::new(
                GatewayErrorKind::Unexpected,
                "Upload ended but the remote image ID could not be verified.",
            )),
        }
    }

    async fn pull_image(
        &self,
        target: &super::registry::RegistryReference,
        progress: tokio::sync::watch::Sender<String>,
    ) -> Result<ImageId, GatewayError> {
        self.require_local_registry()?;
        let exact = target.exact();
        self.ensure_tag_free(&exact).await?;
        let options = bollard::query_parameters::CreateImageOptionsBuilder::new()
            .from_image(target.repository())
            .tag(target.tag())
            .build();
        let mut stream = self.docker.create_image(Some(options), None, None);
        progress.send_replace("Contacting registry…".into());
        while let Some(item) = stream.next().await {
            let item = item.map_err(|error| registry_error(&error))?;
            if item.error_detail.is_some() {
                return Err(transfer_failed());
            }
            let stage = match item.status.as_deref() {
                Some("Downloading") => "Downloading layer",
                Some("Extracting") => "Extracting layer",
                Some("Pull complete" | "Already exists") => "Layer ready",
                Some("Verifying Checksum") => "Verifying layer",
                _ => "Pulling image",
            };
            let bytes = item.progress_detail.and_then(|p| p.current.zip(p.total));
            progress.send_replace(bytes.map_or_else(
                || format!("{stage}…"),
                |(done, total)| format!("{stage} · {done} / {total} bytes"),
            ));
        }
        self.docker
            .inspect_image(&exact, None::<InspectImageOptions>)
            .await
            .ok()
            .and_then(|image| image.id)
            .and_then(ImageId::new)
            .ok_or_else(|| {
                GatewayError::new(
                    GatewayErrorKind::Unexpected,
                    "Pull ended but the local image could not be verified.",
                )
            })
    }

    async fn remove_image(
        &self,
        exact_reference: &str,
    ) -> Result<Vec<ImageRemovalRecord>, GatewayError> {
        let options = RemoveImageOptionsBuilder::default()
            .force(false)
            .noprune(true)
            .build();
        let records = tokio::time::timeout(
            self.request_timeout,
            self.docker
                .remove_image(exact_reference, Some(options), None),
        )
        .await
        .map_err(|_| {
            GatewayError::new(GatewayErrorKind::Timeout, "Docker did not respond in time.")
        })?
        .map_err(|error| map_image_action_error(&error))?;
        Ok(records
            .into_iter()
            .flat_map(|record| {
                record
                    .untagged
                    .map(ImageRemovalRecord::Untagged)
                    .into_iter()
                    .chain(record.deleted.map(ImageRemovalRecord::Deleted))
            })
            .collect())
    }

    async fn volume_files(
        &self,
        volume: &VolumeSummary,
        requests: super::volume_files::Requests,
        cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<(), GatewayError> {
        super::volume_files::read(&self.docker, volume, requests, cancel).await
    }

    async fn create_volume(
        &self,
        request: &crate::domain::NewVolume,
    ) -> Result<VolumeSummary, GatewayError> {
        let name = request.name();
        match self.inspect_volume(name).await {
            Ok(_) => return Err(crate::domain::NewVolume::duplicate()),
            Err(error) if error.kind == GatewayErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        // Docker can return an existing volume with a successful status when a
        // competing create wins. Require proof unique to this POST.
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|_| {
            GatewayError::new(
                GatewayErrorKind::Unexpected,
                "Could not generate a unique volume label.",
            )
        })?;
        let labels = std::collections::HashMap::from([(
            "io.github.native-docker-desktop.creation-id".to_owned(),
            format!("{:032x}", u128::from_be_bytes(bytes)),
        )]);
        let config = bollard::models::VolumeCreateRequest {
            name: Some(name.as_str().to_owned()),
            driver: Some("local".to_owned()),
            labels: Some(labels.clone()),
            ..Default::default()
        };
        let created =
            within_timeout(self.request_timeout, self.docker.create_volume(config)).await?;
        if created.name != name.as_str() || created.driver != "local" || created.labels != labels {
            return Err(GatewayError::new(
                GatewayErrorKind::Conflict,
                "Docker returned a different or pre-existing volume. Check Volumes before trying again.",
            ));
        }
        convert_volume(created)
    }

    async fn inspect_volume(
        &self,
        volume_name: &VolumeName,
    ) -> Result<VolumeDetails, GatewayError> {
        let volume = within_timeout(
            self.request_timeout,
            self.docker.inspect_volume(volume_name.as_str()),
        )
        .await?;
        convert_volume_details(volume)
    }

    async fn remove_volume(&self, volume_name: &VolumeName) -> Result<(), GatewayError> {
        let options = RemoveVolumeOptionsBuilder::default().force(false).build();
        tokio::time::timeout(
            self.request_timeout,
            self.docker
                .remove_volume(volume_name.as_str(), Some(options)),
        )
        .await
        .map_err(|_| {
            GatewayError::new(GatewayErrorKind::Timeout, "Docker did not respond in time.")
        })?
        .map_err(|error| map_volume_action_error(&error))
    }

    async fn container_files(
        &self,
        id: &ContainerId,
        path: &str,
    ) -> Result<super::container_files::Contents, GatewayError> {
        super::container_files::read(&self.docker, id, path).await
    }
    async fn terminal(&self, id: &ContainerId, session: super::terminal::Session) -> Option<i64> {
        super::terminal::run(&self.socket, &self.docker, id, session).await
    }
    async fn inspect_container(
        &self,
        container_id: &ContainerId,
    ) -> Result<ContainerDetails, GatewayError> {
        let inspected = within_timeout(
            self.request_timeout,
            self.docker.inspect_container(
                container_id.as_str(),
                None::<bollard::query_parameters::InspectContainerOptions>,
            ),
        )
        .await?;
        convert_inspected_container(inspected)
    }

    async fn stream_logs(
        &self,
        container_id: &ContainerId,
        follow: bool,
    ) -> Result<ContainerLogStream, GatewayError> {
        let options = LogsOptionsBuilder::default()
            .stdout(true)
            .stderr(true)
            .timestamps(true)
            .tail("500")
            .follow(follow)
            .build();
        let stream = self
            .docker
            .logs(container_id.as_str(), Some(options))
            .map(|item| {
                item.map(convert_log_output)
                    .map_err(|error| map_stream_error(&error, "log"))
            });
        Ok(Box::pin(stream))
    }

    async fn follow_logs_since(
        &self,
        id: &ContainerId,
        since: i32,
    ) -> Result<ContainerLogStream, GatewayError> {
        let options = LogsOptionsBuilder::default()
            .stdout(true)
            .stderr(true)
            .timestamps(true)
            .since(since)
            .tail("all")
            .follow(true)
            .build();
        let stream = self.docker.logs(id.as_str(), Some(options)).map(|item| {
            item.map(convert_log_output)
                .map_err(|error| map_stream_error(&error, "log"))
        });
        Ok(Box::pin(stream))
    }

    async fn sample_stats(&self, id: &ContainerId) -> Result<ContainerStatsSample, GatewayError> {
        let options = StatsOptionsBuilder::default()
            .stream(false)
            .one_shot(true)
            .build();
        self.docker
            .stats(id.as_str(), Some(options))
            .next()
            .await
            .ok_or_else(|| {
                GatewayError::new(GatewayErrorKind::StreamInterrupted, "No statistics sample.")
            })?
            .map(convert_stats)
            .map_err(|error| map_stream_error(&error, "statistics"))
    }

    async fn stream_stats(
        &self,
        container_id: &ContainerId,
    ) -> Result<ContainerStatsStream, GatewayError> {
        let options = StatsOptionsBuilder::default().stream(true).build();
        let stream = self
            .docker
            .stats(container_id.as_str(), Some(options))
            .map(|item| {
                item.map(convert_stats)
                    .map_err(|error| map_stream_error(&error, "statistics"))
            });
        Ok(Box::pin(stream))
    }

    async fn create_container(
        &self,
        request: &crate::domain::run::ValidatedRun,
    ) -> Result<ContainerId, GatewayError> {
        let options = bollard::query_parameters::CreateContainerOptionsBuilder::new()
            .name(&request.draft().name)
            .build();
        let response = within_timeout(
            self.request_timeout,
            self.docker
                .create_container(Some(options), create_body(request)),
        )
        .await
        .map_err(|error| {
            // Engine errors can echo the request, including paths and arguments.
            if error.kind == GatewayErrorKind::Conflict {
                GatewayError::new(error.kind, "The container name is already in use.")
            } else {
                GatewayError::new(error.kind, error.safe_message)
            }
        })?;
        let id = response.id;
        ContainerId::new(id.clone())
            .filter(|_| {
                id.len() == 64
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            })
            .ok_or_else(|| {
                GatewayError::new(
                    GatewayErrorKind::Unexpected,
                    "Docker did not return a full container ID. Check Containers before retrying.",
                )
            })
    }

    async fn start_container(&self, container_id: &ContainerId) -> Result<(), GatewayError> {
        within_timeout(
            self.request_timeout,
            self.docker.start_container(
                container_id.as_str(),
                None::<bollard::query_parameters::StartContainerOptions>,
            ),
        )
        .await
        .map(|_| ())
    }

    async fn stop_container(&self, container_id: &ContainerId) -> Result<(), GatewayError> {
        within_timeout(
            self.request_timeout,
            self.docker.stop_container(
                container_id.as_str(),
                None::<bollard::query_parameters::StopContainerOptions>,
            ),
        )
        .await
        .map(|_| ())
    }

    async fn restart_container(&self, container_id: &ContainerId) -> Result<(), GatewayError> {
        let options = bollard::query_parameters::RestartContainerOptionsBuilder::default()
            .t(10)
            .build();
        within_timeout(
            self.request_timeout,
            self.docker
                .restart_container(container_id.as_str(), Some(options)),
        )
        .await
    }

    async fn remove_container(&self, container_id: &ContainerId) -> Result<(), GatewayError> {
        let options = RemoveContainerOptionsBuilder::default()
            .force(false)
            .v(false)
            .build();
        within_timeout(
            self.request_timeout,
            self.docker
                .remove_container(container_id.as_str(), Some(options)),
        )
        .await
    }

    async fn change_network_link(
        &self,
        link: &crate::domain::NetworkLink,
    ) -> Result<(), GatewayError> {
        use bollard::models::{NetworkConnectRequest, NetworkDisconnectRequest};
        let (network, containers) =
            tokio::try_join!(self.inspect_network(&link.network), self.list_containers())?;
        link.check(&network, &containers, false)?;
        let container = link.container.to_string();
        let id = link.network.as_str();
        if link.disconnecting() {
            within_timeout(
                self.request_timeout,
                self.docker.disconnect_network(
                    id,
                    NetworkDisconnectRequest {
                        container,
                        force: Some(false),
                    },
                ),
            )
            .await
        } else {
            within_timeout(
                self.request_timeout,
                self.docker.connect_network(
                    id,
                    NetworkConnectRequest {
                        container,
                        endpoint_config: None,
                    },
                ),
            )
            .await
        }
    }

    async fn create_network(
        &self,
        request: &crate::domain::NewNetwork,
    ) -> Result<NetworkId, GatewayError> {
        use bollard::models::{Ipam, IpamConfig, NetworkCreateRequest};
        // Check the Engine again in case inventory changed while editing.
        let existing = self.list_networks().await?;
        request.check(&existing)?;
        let config = NetworkCreateRequest {
            name: request.name().into(),
            driver: Some("bridge".into()),
            scope: Some("local".into()),
            internal: Some(request.internal()),
            ipam: request.range().map(|range| Ipam {
                config: Some(vec![IpamConfig {
                    subnet: range.subnet.clone(),
                    ip_range: range.ip_range.clone(),
                    gateway: range.gateway.clone(),
                    ..Default::default()
                }]),
                ..Default::default()
            }),
            ..Default::default()
        };
        let response =
            within_timeout(self.request_timeout, self.docker.create_network(config)).await?;
        NetworkId::new(response.id)
            .filter(|id| {
                id.as_str().len() == 64
                    && id.as_str().bytes().all(|b| b.is_ascii_hexdigit())
                    && existing.iter().all(|net| net.id != *id)
            })
            .ok_or_else(|| malformed_resource("new network"))
    }

    async fn inspect_network(
        &self,
        network_id: &NetworkId,
    ) -> Result<NetworkSummary, GatewayError> {
        let network = within_timeout(
            self.request_timeout,
            self.docker.inspect_network(network_id.as_str(), None),
        )
        .await?;
        convert_inspected_network(network)
    }

    async fn remove_network(&self, network_id: &NetworkId) -> Result<(), GatewayError> {
        within_timeout(
            self.request_timeout,
            self.docker.remove_network(network_id.as_str()),
        )
        .await
    }

    async fn subscribe_events(
        &self,
        cursor: Option<EventCursor>,
    ) -> Result<DockerEventStream, GatewayError> {
        let options = cursor.map(|value| EventsOptionsBuilder::default().since(&value.0).build());
        let stream = self.docker.events(options).filter_map(|event| async move {
            match event {
                Ok(event) => convert_event(event).map(Ok),
                Err(error) => Some(Err(map_stream_error(&error, "event"))),
            }
        });
        Ok(Box::pin(stream))
    }
}

fn create_body(request: &crate::domain::run::ValidatedRun) -> bollard::models::ContainerCreateBody {
    use crate::domain::run::{MountKind, RunNetwork};
    use bollard::models::{ContainerCreateBody, HostConfig, Mount, MountType, PortMap};

    let draft = request.draft();
    let mut bindings = PortMap::new();
    for port in request.ports() {
        let key = format!("{}/{}", port.container_port, port.protocol.as_str());
        bindings
            .entry(key)
            .or_default()
            .get_or_insert_with(Vec::new)
            .push(bollard::models::PortBinding {
                host_ip: Some(port.host_ip.to_string()),
                host_port: Some(port.host_port.to_string()),
            });
    }
    let mounts = draft
        .mounts
        .iter()
        .map(|mount| Mount {
            typ: Some(match mount.kind {
                MountKind::Bind => MountType::BIND,
                MountKind::Volume => MountType::VOLUME,
            }),
            source: Some(mount.source.clone()),
            target: Some(mount.target.clone()),
            read_only: Some(mount.read_only),
            ..Default::default()
        })
        .collect();
    let network = match &draft.network {
        RunNetwork::Bridge => "bridge",
        RunNetwork::None => "none",
        RunNetwork::Custom(id) => id.as_str(),
    };
    ContainerCreateBody {
        image: Some(request.image_id().as_str().to_owned()),
        env: Some(
            draft
                .environment
                .iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect(),
        ),
        cmd: (!draft.command.is_empty()).then(|| draft.command.clone()),
        working_dir: (!draft.working_dir.is_empty()).then(|| draft.working_dir.clone()),
        exposed_ports: Some(bindings.keys().cloned().collect()),
        host_config: Some(HostConfig {
            network_mode: Some(network.to_owned()),
            mounts: Some(mounts),
            port_bindings: Some(bindings),
            readonly_rootfs: Some(draft.read_only_root),
            ..Default::default()
        }),
        ..Default::default()
    }
}

async fn within_timeout<T>(
    duration: Duration,
    request: impl std::future::Future<Output = Result<T, BollardError>>,
) -> Result<T, GatewayError> {
    tokio::time::timeout(duration, request)
        .await
        .map_err(|_| {
            GatewayError::new(GatewayErrorKind::Timeout, "Docker did not respond in time.")
        })?
        .map_err(|error| map_bollard_error(&error))
}

fn convert_container(
    model: bollard::models::ContainerSummary,
) -> Result<ContainerSummary, GatewayError> {
    let id = required_id(model.id, "container", ContainerId::new)?;
    let mut networks: Vec<_> = model
        .network_settings
        .and_then(|settings| settings.networks)
        .map_or_default(|networks| {
            networks
                .into_iter()
                .map(|(name, endpoint)| NetworkAttachment {
                    name,
                    id: endpoint.network_id.and_then(NetworkId::new),
                })
                .collect()
        });
    // Stable ordering prevents a map iteration change restarting observation.
    networks.sort_by(|a, b| a.name.cmp(&b.name));
    let mounts = model
        .mounts
        .unwrap_or_default()
        .into_iter()
        .map(|mount| ContainerMountSummary {
            mount_type: mount.typ,
            name: mount.name,
            source: mount.source,
            destination: mount.destination,
            read_only: mount.rw == Some(false),
        })
        .collect();
    let ports = model
        .ports
        .unwrap_or_default()
        .into_iter()
        .map(|port| PortBinding {
            private_port: port.private_port,
            public_port: port.public_port,
            protocol: port.typ.map(|kind| kind.to_string()),
            host_ip: port.ip,
        })
        .collect();

    Ok(ContainerSummary {
        id,
        names: model.names.unwrap_or_default(),
        image_reference: model.image,
        image_id: model.image_id.and_then(ImageId::new),
        created_at: model.created,
        state: ContainerState::from_engine(model.state.as_ref().map(AsRef::as_ref)),
        status: model.status,
        health: model
            .health
            .and_then(|health| health.status.map(|status| status.to_string())),
        ports,
        mounts,
        networks,
        labels: to_labels(model.labels.unwrap_or_default()),
    })
}

#[allow(clippy::too_many_lines)]
fn convert_inspected_container(
    mut model: bollard::models::ContainerInspectResponse,
) -> Result<ContainerDetails, GatewayError> {
    let serialize = |response: &bollard::models::ContainerInspectResponse| {
        serde_json::to_string_pretty(response).map_err(|_| {
            GatewayError::new(
                GatewayErrorKind::Unexpected,
                "Docker returned container details that could not be displayed.",
            )
        })
    };
    let raw_json = serialize(&model)?;
    // Mask typed values before serialization so quoting, embedded newlines
    // and additional equals signs cannot escape the hidden view or its search.
    let mut environment = Vec::new();
    if let Some(entries) = model.config.as_mut().and_then(|config| config.env.as_mut()) {
        for entry in entries {
            let parsed = EnvironmentEntry::from_engine(entry);
            *entry = parsed.concealed();
            environment.push(parsed);
        }
    }
    let concealed_json = serialize(&model)?;
    let id = required_id(model.id, "container", ContainerId::new)?;
    let config = model.config.unwrap_or_default();
    let state = model.state.unwrap_or_default();
    let ports = model
        .network_settings
        .as_ref()
        .and_then(|settings| settings.ports.as_ref())
        .into_iter()
        .flat_map(|ports| ports.iter())
        .flat_map(|(private, bindings)| {
            let (port, protocol) = private.split_once('/').unwrap_or((private, ""));
            let private_port = port.parse().unwrap_or_default();
            bindings.as_ref().map_or_else(
                || {
                    vec![PortBinding {
                        private_port,
                        public_port: None,
                        protocol: (!protocol.is_empty()).then(|| protocol.to_owned()),
                        host_ip: None,
                    }]
                },
                |bindings| {
                    bindings
                        .iter()
                        .map(|binding| PortBinding {
                            private_port,
                            public_port: binding
                                .host_port
                                .as_deref()
                                .and_then(|value| value.parse().ok()),
                            protocol: (!protocol.is_empty()).then(|| protocol.to_owned()),
                            host_ip: binding.host_ip.clone(),
                        })
                        .collect()
                },
            )
        })
        .collect();
    let networks = model
        .network_settings
        .as_ref()
        .and_then(|settings| settings.networks.as_ref())
        .into_iter()
        .flat_map(|networks| networks.iter())
        .map(|(name, settings)| ContainerNetwork {
            name: name.clone(),
            ipv4_address: settings.ip_address.clone(),
            ipv6_address: settings.global_ipv6_address.clone(),
        })
        .collect();
    let mounts = model
        .mounts
        .unwrap_or_default()
        .into_iter()
        .map(|mount| ContainerMount {
            mount_type: mount.typ,
            source: mount.source,
            destination: mount.destination,
            mode: mount.mode,
            writable: mount.rw,
        })
        .collect();
    let restart_policy = model
        .host_config
        .and_then(|config| config.restart_policy)
        .and_then(|policy| {
            policy.name.map(|name| match policy.maximum_retry_count {
                Some(retries) if retries > 0 => format!("{name} ({retries} retries)"),
                _ => name.to_string(),
            })
        });
    let health = state
        .health
        .and_then(|health| health.status.map(|status| status.to_string()));
    Ok(ContainerDetails {
        id,
        name: model.name,
        created_at: model.created,
        image: model.image.or(config.image),
        command: model.path.map(|path| match model.args {
            Some(args) if !args.is_empty() => format!("{path} {}", args.join(" ")),
            _ => path,
        }),
        entrypoint: config.entrypoint.unwrap_or_default(),
        working_dir: config.working_dir,
        user: config.user,
        state: ContainerDetailState {
            status: state.status.map(|value| value.to_string()),
            running: state.running,
            health,
            exit_code: state.exit_code,
            error: state.error,
            started_at: state.started_at,
            finished_at: state.finished_at,
            restart_count: model.restart_count,
        },
        restart_policy,
        ports,
        mounts,
        networks,
        labels: to_labels(config.labels.unwrap_or_default()),
        environment,
        concealed_json,
        raw_json,
    })
}

fn convert_log_output(output: bollard::container::LogOutput) -> LogRecord {
    let (channel, bytes) = match output {
        bollard::container::LogOutput::StdOut { message } => (LogChannel::Stdout, message),
        bollard::container::LogOutput::StdErr { message } => (LogChannel::Stderr, message),
        bollard::container::LogOutput::Console { message }
        | bollard::container::LogOutput::StdIn { message } => (LogChannel::Combined, message),
    };
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let (timestamp, text) = match text.split_once(' ') {
        Some((timestamp, remainder)) if timestamp.contains('T') => {
            (Some(timestamp.to_owned()), remainder.to_owned())
        }
        _ => (None, text),
    };
    LogRecord {
        timestamp,
        channel,
        text,
    }
}

fn convert_stats(model: bollard::models::ContainerStatsResponse) -> ContainerStatsSample {
    let cpu = model.cpu_stats.unwrap_or_default();
    let memory = model.memory_stats.unwrap_or_default();
    let (network_rx, network_tx) = model
        .networks
        .filter(|networks| !networks.is_empty())
        .map_or((None, None), |networks| {
            networks
                .into_values()
                .fold((Some(0_u64), Some(0_u64)), |(rx, tx), item| {
                    (
                        rx.and_then(|total| {
                            item.rx_bytes.and_then(|value| total.checked_add(value))
                        }),
                        tx.and_then(|total| {
                            item.tx_bytes.and_then(|value| total.checked_add(value))
                        }),
                    )
                })
        });
    let (block_read, block_write) = model
        .blkio_stats
        .and_then(|stats| stats.io_service_bytes_recursive)
        .map_or((None, None), |entries| {
            let total = |op: &str| {
                let mut values = entries
                    .iter()
                    .filter(|entry| entry.op.as_deref() == Some(op))
                    .map(|entry| entry.value);
                let first = values.next()??;
                values.try_fold(first, |sum, value| sum.checked_add(value?))
            };
            (total("Read"), total("Write"))
        });
    ContainerStatsSample {
        read_at: model
            .read
            .as_deref()
            .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
            .and_then(|time| time.timestamp_nanos_opt())
            .and_then(|nanos| u64::try_from(nanos).ok())
            .map(std::time::Duration::from_nanos),
        cpu_total: cpu.cpu_usage.and_then(|usage| usage.total_usage),
        system_cpu: cpu.system_cpu_usage,
        online_cpus: cpu.online_cpus,
        memory_usage: memory.usage.or(memory.privateworkingset),
        memory_limit: memory.limit,
        network_rx,
        network_tx,
        block_read,
        block_write,
    }
}

fn normalize_usage(response: bollard::models::SystemDataUsageResponse) -> crate::domain::DiskUsage {
    // The Engine accounts for shared image layers. Individual image sizes overlap.
    let images = response
        .image_usage
        .and_then(|usage| usage.total_size)
        .filter(|v| *v >= 0);
    let mut volume_sizes = BTreeMap::new();
    let volumes = response.volume_usage.and_then(|usage| {
        let items = usage.items?;
        let mut complete = usage.total_count == i64::try_from(items.len()).ok();
        for item in items {
            let name = item["Name"].as_str().and_then(VolumeName::new);
            let size = item["UsageData"]["Size"].as_i64().filter(|v| *v >= 0);
            if let (Some(name), Some(size)) = (name, size) {
                complete &= volume_sizes.insert(name, size).is_none();
            } else {
                complete = false;
            }
        }
        let sum = volume_sizes
            .values()
            .copied()
            .try_fold(0i64, i64::checked_add)?;
        (complete && usage.total_size.is_none_or(|v| v == sum)).then_some(sum)
    });
    let exclusive_cache = response.build_cache_usage.and_then(|usage| {
        let items = usage.items?;
        if usage.total_count != i64::try_from(items.len()).ok() {
            return None;
        }
        let mut ids = std::collections::BTreeSet::new();
        items.iter().try_fold(0i64, |sum, item| {
            let id = item["ID"].as_str()?;
            if id.is_empty() || !ids.insert(id) {
                return None;
            }
            if item["Shared"].as_bool()? {
                return Some(sum);
            }
            sum.checked_add(item["Size"].as_i64().filter(|v| *v >= 0)?)
        })
    });
    crate::domain::DiskUsage {
        images,
        volumes,
        exclusive_cache,
        volume_sizes,
    }
}

fn convert_image(model: bollard::models::ImageSummary) -> Result<ImageSummary, GatewayError> {
    let id = required_id(Some(model.id), "image", ImageId::new)?;
    Ok(ImageSummary {
        id,
        repository_tags: model.repo_tags,
        digests: model.repo_digests,
        created_at: Some(model.created),
        size_bytes: Some(model.size),
        labels: to_labels(model.labels),
    })
}

fn convert_inspected_image(
    model: bollard::models::ImageInspect,
) -> Result<ImageDetails, GatewayError> {
    let image_id = required_id(model.id, "image", ImageId::new)?;
    let config = model.config.unwrap_or_default();
    let mut exposed_ports = config.exposed_ports.unwrap_or_default();
    exposed_ports.sort();
    exposed_ports.dedup();
    Ok(ImageDetails {
        image_id,
        architecture: model.architecture,
        operating_system: model.os,
        labels: to_labels(config.labels.unwrap_or_default()),
        exposed_ports,
    })
}

pub(super) fn convert_volume(
    model: bollard::models::Volume,
) -> Result<VolumeSummary, GatewayError> {
    let name = required_id(Some(model.name), "volume", VolumeName::new)?;
    Ok(VolumeSummary {
        name,
        driver: Some(model.driver),
        mount_point: Some(model.mountpoint),
        created_at: model.created_at,
        scope: model.scope.map(|scope| scope.to_string()),
        labels: to_labels(model.labels),
        options: to_labels(model.options),
        status: model
            .status
            .unwrap_or_default()
            .into_iter()
            .filter_map(|line| {
                line.split_once('=')
                    .map(|(key, value)| (key.to_owned(), value.to_owned()))
            })
            .collect(),
    })
}

fn convert_volume_details(model: bollard::models::Volume) -> Result<VolumeDetails, GatewayError> {
    let summary = convert_volume(model)?;
    Ok(VolumeDetails {
        name: summary.name,
        driver: summary.driver,
        mount_point: summary.mount_point,
        created_at: summary.created_at,
        scope: summary.scope,
        labels: summary.labels,
        options: summary.options,
        status: summary.status,
    })
}

fn convert_network(model: bollard::models::Network) -> Result<NetworkSummary, GatewayError> {
    let id = required_id(model.id, "network", NetworkId::new)?;
    let name = model
        .name
        .ok_or_else(|| malformed_resource("network name"))?;
    Ok(NetworkSummary {
        id,
        name,
        driver: model.driver,
        scope: model.scope,
        internal: model.internal,
        attachable: model.attachable,
        ingress: model.ingress,
        labels: to_labels(model.labels.unwrap_or_default()),
        ranges: network_ranges(model.ipam),
        endpoints: None,
    })
}

fn nonblank(field: Option<String>) -> Option<String> {
    field.filter(|s| !s.trim().is_empty())
}

fn network_ranges(ipam: Option<bollard::models::Ipam>) -> Vec<NetworkRange> {
    ipam.and_then(|ipam| ipam.config)
        .unwrap_or_default()
        .into_iter()
        .map(|config| NetworkRange {
            subnet: nonblank(config.subnet),
            gateway: nonblank(config.gateway),
            ip_range: nonblank(config.ip_range),
        })
        .collect()
}

fn convert_inspected_network(
    model: bollard::models::NetworkInspect,
) -> Result<NetworkSummary, GatewayError> {
    let id = required_id(model.id, "network", NetworkId::new)?;
    let name = model
        .name
        .ok_or_else(|| malformed_resource("network name"))?;
    Ok(NetworkSummary {
        id,
        name,
        driver: model.driver,
        scope: model.scope,
        internal: model.internal,
        attachable: model.attachable,
        ingress: model.ingress,
        labels: to_labels(model.labels.unwrap_or_default()),
        ranges: network_ranges(model.ipam),
        endpoints: model.containers.map(|items| {
            items
                .into_iter()
                .map(|(key, item)| {
                    (
                        key,
                        NetworkEndpoint {
                            endpoint_id: nonblank(item.endpoint_id),
                            name: nonblank(item.name),
                            ipv4: nonblank(item.ipv4_address),
                            ipv6: nonblank(item.ipv6_address),
                        },
                    )
                })
                .collect()
        }),
    })
}

fn convert_event(event: bollard::models::EventMessage) -> Option<DockerEvent> {
    let category = match event.typ?.to_string().as_str() {
        "container" => ResourceCategoryKind::Containers,
        "image" => ResourceCategoryKind::Images,
        "volume" => ResourceCategoryKind::Volumes,
        "network" => ResourceCategoryKind::Networks,
        _ => return None,
    };
    let actor = event.actor.unwrap_or_default();
    let action_text = event.action.unwrap_or_default();
    Some(DockerEvent {
        category,
        action: event_action(&action_text),
        actor_id: actor.id.unwrap_or_default(),
        attributes: to_labels(actor.attributes.unwrap_or_default()),
        timestamp_seconds: event
            .time
            .or_else(|| event.time_nano.map(|n| n / 1_000_000_000))
            .unwrap_or_default(),
        timestamp_nanos: event.time_nano,
    })
}

fn event_action(value: &str) -> DockerEventAction {
    match value {
        "create" => DockerEventAction::Create,
        "start" => DockerEventAction::Start,
        "stop" => DockerEventAction::Stop,
        "die" => DockerEventAction::Die,
        "destroy" => DockerEventAction::Destroy,
        "remove" => DockerEventAction::Remove,
        "connect" => DockerEventAction::Connect,
        "disconnect" => DockerEventAction::Disconnect,
        "update" => DockerEventAction::Update,
        unknown => DockerEventAction::Unknown(unknown.to_owned()),
    }
}

fn required_id<T>(
    value: Option<String>,
    resource_name: &str,
    constructor: impl FnOnce(String) -> Option<T>,
) -> Result<T, GatewayError> {
    value
        .and_then(constructor)
        .ok_or_else(|| malformed_resource(resource_name))
}

fn malformed_resource(resource_name: &str) -> GatewayError {
    GatewayError::new(
        GatewayErrorKind::Unexpected,
        format!("Docker returned a {resource_name} without a valid immutable ID."),
    )
}

fn to_labels(values: std::collections::HashMap<String, String>) -> BTreeMap<String, String> {
    values.into_iter().collect()
}

fn map_stream_error(error: &BollardError, stream: &str) -> GatewayError {
    let mut mapped = map_bollard_error(error);
    if matches!(
        mapped.kind,
        GatewayErrorKind::Unexpected | GatewayErrorKind::DaemonUnavailable
    ) {
        mapped.kind = GatewayErrorKind::StreamInterrupted;
        mapped.safe_message = Arc::from(format!("The Docker {stream} stream was interrupted."));
    }
    mapped
}

fn transport_kind(error: &dyn std::error::Error) -> GatewayErrorKind {
    let mut cause = error.source();
    while let Some(err) = cause {
        if let Some(io) = err.downcast_ref::<std::io::Error>() {
            match io.kind() {
                std::io::ErrorKind::PermissionDenied => return GatewayErrorKind::PermissionDenied,
                std::io::ErrorKind::NotFound => return GatewayErrorKind::SocketMissing,
                _ => {}
            }
        }
        cause = err.source();
    }
    GatewayErrorKind::DaemonUnavailable
}

fn map_bollard_error(error: &BollardError) -> GatewayError {
    let kind = match &error {
        BollardError::SocketNotFoundError(_) => GatewayErrorKind::SocketMissing,
        BollardError::RequestTimeoutError => GatewayErrorKind::Timeout,
        BollardError::APIVersionParseError { .. } => GatewayErrorKind::IncompatibleApi,
        BollardError::DockerResponseServerError {
            status_code: 400,
            message,
        } if message.contains("client version")
            || message.contains("Minimum supported API version")
            || message.contains("client is newer than server") =>
        {
            GatewayErrorKind::IncompatibleApi
        }
        BollardError::DockerResponseServerError { status_code, .. } => match status_code {
            401 | 403 => GatewayErrorKind::PermissionDenied,
            404 => GatewayErrorKind::NotFound,
            409 => GatewayErrorKind::Conflict,
            400..=499 => GatewayErrorKind::InvalidRequest,
            _ => GatewayErrorKind::DaemonUnavailable,
        },
        BollardError::IOError { err } if err.kind() == std::io::ErrorKind::NotFound => {
            GatewayErrorKind::SocketMissing
        }
        BollardError::IOError { err } if err.kind() == std::io::ErrorKind::PermissionDenied => {
            GatewayErrorKind::PermissionDenied
        }
        BollardError::IOError { .. }
        | BollardError::HyperResponseError { .. }
        | BollardError::HyperLegacyError { .. } => transport_kind(error),
        _ => GatewayErrorKind::Unexpected,
    };
    let safe_message = match kind {
        GatewayErrorKind::SocketMissing => "Docker's local socket was not found.",
        GatewayErrorKind::PermissionDenied => "Your user cannot access Docker's local socket.",
        GatewayErrorKind::DaemonUnavailable => "Docker is unavailable or stopped responding.",
        GatewayErrorKind::IncompatibleApi => {
            "Docker's API version is incompatible with this application."
        }
        GatewayErrorKind::Timeout => "Docker did not respond in time.",
        GatewayErrorKind::NotFound => "The requested Docker resource no longer exists.",
        GatewayErrorKind::Conflict => {
            "Docker could not complete the request because the resource changed."
        }
        GatewayErrorKind::InvalidRequest => "Docker rejected the request.",
        GatewayErrorKind::Unexpected => "Docker returned an unexpected error.",
        GatewayErrorKind::UnsupportedEndpoint
        | GatewayErrorKind::StreamInterrupted
        | GatewayErrorKind::Cancelled => "Docker operation failed.",
    };
    GatewayError::with_source(kind, safe_message, error)
}

fn map_image_action_error(error: &BollardError) -> GatewayError {
    let mut mapped = map_bollard_error(error);
    if let BollardError::DockerResponseServerError {
        status_code: 409,
        message,
    } = error
    {
        let message = message.split_whitespace().collect::<Vec<_>>().join(" ");
        let message = if message.chars().count() > 500 {
            format!("{}…", message.chars().take(500).collect::<String>())
        } else {
            message
        };
        mapped.safe_message = Arc::from(format!("Docker blocked image removal: {message}"));
    }
    mapped
}

fn map_volume_action_error(error: &BollardError) -> GatewayError {
    let mut mapped = map_bollard_error(error);
    if let BollardError::DockerResponseServerError {
        status_code: 409,
        message,
    } = error
    {
        let message = message.split_whitespace().collect::<Vec<_>>().join(" ");
        let message = if message.chars().count() > 500 {
            format!("{}…", message.chars().take(500).collect::<String>())
        } else {
            message
        };
        mapped.safe_message = Arc::from(format!("Docker blocked volume removal: {message}"));
    }
    mapped
}

#[cfg(test)]
mod tests {
    #[test]
    fn project_links_require_exact_network_ids_and_named_volume_mounts() {
        use crate::domain::{
            ComposeProjectName, ConnectionGeneration, InventorySnapshot, ResourceCategoryKind,
            ResourceLink, build_deletion_plan, project_resources,
        };
        use serde_json::json;

        let mut snapshot = InventorySnapshot::loading(ConnectionGeneration::default());
        let project = ComposeProjectName::new("one").unwrap();
        snapshot.containers.succeed(
            ["one", "two"]
                .map(|name| {
                    let model = json!({
                        "Id":name,"State":"exited","Labels":{"com.docker.compose.project":name},
                        "NetworkSettings":{"Networks":{
                            "external":{"NetworkID":"same-prefix-1"},
                            "missing":{"NetworkID":"gone"},
                            "unknown":{}
                        }},
                        "Mounts":[
                            {"Type":"volume","Name":"data","Destination":"/app"},
                            {"Type":"volume","Name":"data","Destination":"/app2"},
                            {"Type":"volume","Name":"lost"},
                            {"Type":"bind","Name":"bind","Source":"/data"}
                        ]
                    });
                    super::convert_container(serde_json::from_value(model).unwrap()).unwrap()
                })
                .into(),
        );
        snapshot.networks.succeed([
            json!({"Id":"same-prefix-2","Name":"external","Labels":{"com.docker.compose.project":"one"}}),
            json!({"Id":"same-prefix-1","Name":"external"}),
            json!({"Id":"new","Name":"missing"}),
            json!({"Id":"unknown","Name":"unknown"}),
        ].map(|model| super::convert_network(serde_json::from_value(model).unwrap()).unwrap()).into());
        snapshot.volumes.succeed(vec![
            super::convert_volume(bollard::models::Volume {
                name: "data".to_owned(),
                ..Default::default()
            })
            .unwrap(),
        ]);

        let networks = project_resources(&snapshot, &project, ResourceCategoryKind::Networks);
        assert_eq!(networks.len(), 3);
        assert_eq!(
            networks[0].link,
            Some(ResourceLink::Network(
                super::NetworkId::new("same-prefix-1").unwrap()
            ))
        );
        assert!(networks[0].shared && !networks[0].compose_owned);
        assert!(networks[1..].iter().all(|row| row.link.is_none()));
        let volumes = project_resources(&snapshot, &project, ResourceCategoryKind::Volumes);
        assert_eq!(volumes.len(), 2);
        assert_eq!(volumes[0].members, ["one"]);
        assert!(volumes[0].shared && !volumes[0].compose_owned);
        assert_eq!(
            volumes[0].link,
            Some(ResourceLink::Volume(
                super::VolumeName::new("data").unwrap()
            ))
        );
        assert!(volumes[1].link.is_none());
        let plan = build_deletion_plan(
            project,
            snapshot.generation,
            snapshot.captured_at,
            &snapshot.containers.values,
            snapshot.containers.freshness,
            &snapshot.networks.values,
            snapshot.networks.freshness,
        )
        .unwrap();
        assert_eq!(plan.networks.len(), 1);
        assert_eq!(plan.networks[0].network_id.as_str(), "same-prefix-2");
    }

    #[test]
    fn network_inspection_preserves_address_pairs_and_raw_owner_keys() {
        let data = serde_json::json!({"Id":"id","Name":"test",
            "IPAM":{"Config":[{"Subnet":"10.1.0.0/16","Gateway":"10.1.0.1","IPRange":"10.1.1.0/24"},
                                {"Subnet":"fd00::/64","Gateway":""}]},
            "Containers":{"owner":{"EndpointID":"other","Name":"app","IPv4Address":"10.1.1.2/16","IPv6Address":"fd00::2/64"},
                          "lb-test":{"IPv4Address":""}}
        });
        let network =
            super::convert_inspected_network(serde_json::from_value(data).unwrap()).unwrap();
        assert_eq!(network.ranges.len(), 2);
        let first = &network.ranges[0];
        assert_eq!(first.subnet.as_deref(), Some("10.1.0.0/16"));
        assert_eq!(first.gateway.as_deref(), Some("10.1.0.1"));
        assert_eq!(first.ip_range.as_deref(), Some("10.1.1.0/24"));
        assert_eq!(network.ranges[1].subnet.as_deref(), Some("fd00::/64"));
        assert_eq!(network.ranges[1].gateway, None);
        let endpoints = network.endpoints.unwrap();
        assert_eq!(endpoints["owner"].ipv4.as_deref(), Some("10.1.1.2/16"));
        assert_eq!(endpoints["owner"].ipv6.as_deref(), Some("fd00::2/64"));
        assert_eq!(endpoints["lb-test"].ipv4, None);
    }

    #[test]
    fn network_flags_preserve_missing_values_for_list_and_inspection() {
        let data = serde_json::json!({"Id":"id","Name":"test","Internal":false,"Attachable":true});
        let listed = super::convert_network(serde_json::from_value(data.clone()).unwrap()).unwrap();
        let inspected =
            super::convert_inspected_network(serde_json::from_value(data).unwrap()).unwrap();
        assert_eq!(listed, inspected);
        assert_eq!(listed.internal, Some(false));
        assert_eq!(listed.attachable, Some(true));
        assert_eq!(listed.ingress, None);
    }

    #[test]
    fn stats_preserve_collection_time_and_partial_counter_gaps() {
        let model = serde_json::from_value(serde_json::json!({
            "read": "1970-01-01T01:00:02.500000000+01:00",
            "networks": { "eth0": { "rx_bytes": 64 }, "eth1": { "rx_bytes": 2, "tx_bytes": 3 } },
            "blkio_stats": { "io_service_bytes_recursive": [
                {"op":"Read", "value":10}, {"op":"Read"}, {"op":"Write","value":12}
            ] }
        }))
        .unwrap();
        let stats = super::convert_stats(model);
        assert_eq!(stats.read_at, Some(std::time::Duration::from_millis(2500)));
        assert_eq!(stats.network_rx, Some(66));
        assert_eq!(stats.network_tx, None);
        assert_eq!(stats.block_read, None);
        assert_eq!(stats.block_write, Some(12));
    }

    #[test]
    fn inspect_json_requires_reveal_and_debug_excludes_the_payload() {
        let model = serde_json::from_value(serde_json::json!({
            "Id": "fixture",
            "Config": {
                "Env": ["TOKEN=sensitive=one\nsecond", "EMPTY=", "UNSET"],
                "Image": "test-payload"
            }
        }))
        .unwrap();
        let details = super::convert_inspected_container(model).unwrap();
        let hidden = details.inspect_json(false);
        let visible = details.inspect_json(true);
        assert!(hidden.contains("TOKEN=••••••"));
        assert!(!hidden.contains("sensitive"));
        assert!(!hidden.contains("second"));
        assert!(visible.contains(r"TOKEN=sensitive=one\nsecond"));
        assert_eq!(
            details.environment[0].value.as_deref(),
            Some("sensitive=one\nsecond")
        );
        let debug = format!("{details:?} {:?}", details.environment);
        assert!(!debug.contains("sensitive"));
        assert!(!debug.contains("test-payload"));
    }

    use super::{convert_inspected_image, convert_volume_details, event_action};
    use crate::domain::{DockerEventAction, ImageId, VolumeName};

    #[test]
    fn unknown_event_action_is_preserved() {
        assert_eq!(
            event_action("future-action"),
            DockerEventAction::Unknown("future-action".to_owned())
        );
    }

    #[test]
    fn image_inspection_preserves_platform_labels_and_ports() {
        let details = convert_inspected_image(bollard::models::ImageInspect {
            id: Some("sha256:abc".to_owned()),
            architecture: Some("amd64".to_owned()),
            os: Some("linux".to_owned()),
            config: Some(bollard::models::ImageConfig {
                exposed_ports: Some(vec!["443/tcp".to_owned(), "80/tcp".to_owned()]),
                labels: Some(std::collections::HashMap::from([(
                    "org.example.name".to_owned(),
                    "demo".to_owned(),
                )])),
                ..Default::default()
            }),
            ..Default::default()
        })
        .expect("valid inspect response");

        assert_eq!(details.image_id, ImageId::new("sha256:abc").expect("ID"));
        assert_eq!(details.architecture.as_deref(), Some("amd64"));
        assert_eq!(details.exposed_ports, ["443/tcp", "80/tcp"]);
        assert_eq!(details.labels["org.example.name"], "demo");
    }

    #[test]
    fn volume_inspection_preserves_optional_metadata() {
        let details = convert_volume_details(bollard::models::Volume {
            name: "data".to_owned(),
            driver: "local".to_owned(),
            mountpoint: "/var/lib/docker/volumes/data/_data".to_owned(),
            labels: std::collections::HashMap::from([("purpose".to_owned(), "test".to_owned())]),
            options: std::collections::HashMap::from([("type".to_owned(), "tmpfs".to_owned())]),
            ..Default::default()
        })
        .expect("valid volume");

        assert_eq!(details.name, VolumeName::new("data").expect("name"));
        assert_eq!(details.driver.as_deref(), Some("local"));
        assert_eq!(details.labels["purpose"], "test");
        assert_eq!(details.options["type"], "tmpfs");
    }
}

#[cfg(test)]
mod usage_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn disk_usage_excludes_shared_layers_and_shared_build_cache() {
        let response = json!({
            "ImageUsage": {"TotalSize":100, "Items":[{"Size":90},{"Size":80}]},
            "VolumeUsage":{"TotalCount":1,"Items":[{"Name":"data","UsageData":{"Size":24}}]},
            "BuildCacheUsage":{"TotalCount":2,"TotalSize":52,"Items":[
                {"ID":"a","Shared":true,"Size":40},{"ID":"b","Shared":false,"Size":12}]}
        });
        let result = normalize_usage(serde_json::from_value(response).unwrap());
        assert_eq!(result.total(), Some(136));
        assert_eq!(result.exclusive_cache, Some(12));
    }

    #[test]
    fn disk_usage_partial_replies_preserve_known_volume_and_suppress_total() {
        let response = json!({
            "VolumeUsage":{"TotalCount":2,"TotalSize":24,"Items":[
                {"Name":"data","UsageData":{"Size":24}},{"Name":"remote","UsageData":{"Size":-1}}]},
            "BuildCacheUsage":{"TotalCount":2,"Items":[{"ID":"b","Shared":false,"Size":12}]}
        });
        let result = normalize_usage(serde_json::from_value(response).unwrap());
        assert_eq!(result.volume_sizes[&VolumeName::new("data").unwrap()], 24);
        assert_eq!(
            (result.volumes, result.exclusive_cache, result.total()),
            (None, None, None)
        );
    }
}
