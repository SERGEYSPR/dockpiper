use crate::domain::{
    ConnectionInfo, ContainerId, ContainerSummary, DockerEvent, EngineEndpoint, EventCursor,
    GatewayError, ImageSummary, NetworkId, NetworkSummary, VolumeSummary,
};
use async_trait::async_trait;
use futures_util::Stream;
use std::{pin::Pin, sync::Arc};

pub type DockerEventStream = Pin<Box<dyn Stream<Item = Result<DockerEvent, GatewayError>> + Send>>;

#[async_trait]
pub trait DockerGateway: Send + Sync {
    async fn list_containers(&self) -> Result<Vec<ContainerSummary>, GatewayError>;
    async fn list_images(&self) -> Result<Vec<ImageSummary>, GatewayError>;
    async fn list_volumes(&self) -> Result<Vec<VolumeSummary>, GatewayError>;
    async fn list_networks(&self) -> Result<Vec<NetworkSummary>, GatewayError>;
    async fn start_container(&self, _: &ContainerId) -> Result<(), GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::Unexpected,
            "This Docker connection does not support lifecycle actions.",
        ))
    }
    async fn stop_container(&self, _: &ContainerId) -> Result<(), GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::Unexpected,
            "This Docker connection does not support lifecycle actions.",
        ))
    }
    async fn remove_container(&self, _: &ContainerId) -> Result<(), GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::Unexpected,
            "This Docker connection does not support lifecycle actions.",
        ))
    }
    async fn inspect_network(&self, _: &NetworkId) -> Result<NetworkSummary, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::Unexpected,
            "This Docker connection does not support network inspection.",
        ))
    }
    async fn remove_network(&self, _: &NetworkId) -> Result<(), GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::Unexpected,
            "This Docker connection does not support network removal.",
        ))
    }
    async fn subscribe_events(
        &self,
        cursor: Option<EventCursor>,
    ) -> Result<DockerEventStream, GatewayError>;
}

pub struct ConnectedGateway {
    pub info: ConnectionInfo,
    pub gateway: Arc<dyn DockerGateway>,
}

#[async_trait]
pub trait DockerGatewayFactory: Send + Sync {
    async fn connect(&self, endpoint: &EngineEndpoint) -> Result<ConnectedGateway, GatewayError>;
}
