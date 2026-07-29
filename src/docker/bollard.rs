use crate::{
    docker::{ConnectedGateway, DockerEventStream, DockerGateway, DockerGatewayFactory},
    domain::{
        ConnectionInfo, ContainerId, ContainerState, ContainerSummary, DockerEvent,
        DockerEventAction, EngineEndpoint, EventCursor, GatewayError, GatewayErrorKind, ImageId,
        ImageSummary, NetworkId, NetworkSummary, PortBinding, ResourceCategoryKind, VolumeName,
        VolumeSummary,
    },
};
use async_trait::async_trait;
use bollard::{
    API_DEFAULT_VERSION, Docker,
    errors::Error as BollardError,
    query_parameters::{
        EventsOptionsBuilder, ListContainersOptionsBuilder, RemoveContainerOptionsBuilder,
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

#[derive(Clone, Debug)]
struct BollardGateway {
    docker: Docker,
    request_timeout: Duration,
}

#[async_trait]
impl DockerGatewayFactory for BollardGatewayFactory {
    async fn connect(&self, endpoint: &EngineEndpoint) -> Result<ConnectedGateway, GatewayError> {
        let path = endpoint.socket_path().to_str().ok_or_else(|| {
            GatewayError::new(
                GatewayErrorKind::InvalidRequest,
                "The configured Docker socket path is not valid UTF-8.",
            )
        })?;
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
            rootless_hint: None,
        };

        Ok(ConnectedGateway {
            info,
            gateway: Arc::new(BollardGateway {
                docker,
                request_timeout: self.request_timeout,
            }),
        })
    }
}

#[async_trait]
impl DockerGateway for BollardGateway {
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

    async fn start_container(&self, container_id: &ContainerId) -> Result<(), GatewayError> {
        within_timeout(
            self.request_timeout,
            self.docker.start_container(
                container_id.as_str(),
                None::<bollard::query_parameters::StartContainerOptions>,
            ),
        )
        .await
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
                Err(error) => Some(Err(map_stream_error(&error))),
            }
        });
        Ok(Box::pin(stream))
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
    let networks = model
        .network_settings
        .and_then(|settings| settings.networks)
        .map(|networks| networks.into_keys().collect())
        .unwrap_or_default();
    let mounts = model
        .mounts
        .unwrap_or_default()
        .into_iter()
        .filter_map(|mount| mount.destination.or(mount.name).or(mount.source))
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

fn convert_volume(model: bollard::models::Volume) -> Result<VolumeSummary, GatewayError> {
    let name = required_id(Some(model.name), "volume", VolumeName::new)?;
    Ok(VolumeSummary {
        name,
        driver: Some(model.driver),
        mount_point: Some(model.mountpoint),
        created_at: model.created_at.map(|value| value.to_string()),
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
        internal: model.internal.unwrap_or(false),
        attachable: model.attachable.unwrap_or(false),
        ingress: model.ingress.unwrap_or(false),
        labels: to_labels(model.labels.unwrap_or_default()),
        attached_endpoint_ids: Vec::new(),
    })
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
        internal: model.internal.unwrap_or(false),
        attachable: model.attachable.unwrap_or(false),
        ingress: model.ingress.unwrap_or(false),
        labels: to_labels(model.labels.unwrap_or_default()),
        attached_endpoint_ids: model.containers.unwrap_or_default().into_keys().collect(),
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
        timestamp_seconds: event.time.unwrap_or_default(),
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

fn map_stream_error(error: &BollardError) -> GatewayError {
    let mut mapped = map_bollard_error(error);
    if matches!(
        mapped.kind,
        GatewayErrorKind::Unexpected | GatewayErrorKind::DaemonUnavailable
    ) {
        mapped.kind = GatewayErrorKind::StreamInterrupted;
        mapped.safe_message = Arc::from("The Docker event stream was interrupted.");
    }
    mapped
}

fn map_bollard_error(error: &BollardError) -> GatewayError {
    let kind = match &error {
        BollardError::SocketNotFoundError(_) => GatewayErrorKind::SocketMissing,
        BollardError::RequestTimeoutError => GatewayErrorKind::Timeout,
        BollardError::APIVersionParseError { .. } => GatewayErrorKind::IncompatibleApi,
        BollardError::DockerResponseServerError { status_code, .. } => match status_code {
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
        | BollardError::HyperLegacyError { .. } => GatewayErrorKind::DaemonUnavailable,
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

#[cfg(test)]
mod tests {
    use super::event_action;
    use crate::domain::DockerEventAction;

    #[test]
    fn unknown_event_action_is_preserved() {
        assert_eq!(
            event_action("future-action"),
            DockerEventAction::Unknown("future-action".to_owned())
        );
    }
}
