use crate::domain::{
    ConnectionInfo, ContainerDetails, ContainerId, ContainerStatsSample, ContainerSummary,
    DockerEvent, EngineEndpoint, EventCursor, GatewayError, ImageDetails, ImageId,
    ImageRemovalRecord, ImageSummary, LogRecord, NetworkId, NetworkSummary, VolumeDetails,
    VolumeName, VolumeSummary,
};
use async_trait::async_trait;
use futures_util::Stream;
use std::{pin::Pin, sync::Arc};

pub type DockerEventStream = Pin<Box<dyn Stream<Item = Result<DockerEvent, GatewayError>> + Send>>;
pub type ContainerLogStream = Pin<Box<dyn Stream<Item = Result<LogRecord, GatewayError>> + Send>>;
pub type ContainerStatsStream =
    Pin<Box<dyn Stream<Item = Result<ContainerStatsSample, GatewayError>> + Send>>;

#[async_trait]
pub trait DockerGateway: Send + Sync {
    async fn disk_usage(&self) -> Result<crate::domain::DiskUsage, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::IncompatibleApi,
            "Disk usage unavailable.",
        ))
    }
    async fn list_containers(&self) -> Result<Vec<ContainerSummary>, GatewayError>;
    async fn list_images(&self) -> Result<Vec<ImageSummary>, GatewayError>;
    async fn list_volumes(&self) -> Result<Vec<VolumeSummary>, GatewayError>;
    async fn list_networks(&self) -> Result<Vec<NetworkSummary>, GatewayError>;
    async fn inspect_image(&self, _: &ImageId) -> Result<ImageDetails, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::Unexpected,
            "This Docker connection does not support image inspection.",
        ))
    }
    async fn tag_image(
        &self,
        _: &ImageId,
        _: &super::registry::LocalTag,
    ) -> Result<(), GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::IncompatibleApi,
            "This connection does not support image tagging.",
        ))
    }
    async fn build_image(
        &self,
        _: super::build::Request,
        _: tokio::sync::mpsc::Sender<crate::docker::build::Output>,
    ) -> Result<ImageId, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::IncompatibleApi,
            "Classic builder unavailable.",
        ))
    }
    async fn push_image(
        &self,
        _: &ImageId,
        _: &super::registry::RegistryReference,
        _: tokio::sync::watch::Sender<String>,
    ) -> Result<String, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::IncompatibleApi,
            "This connection does not support image pushes.",
        ))
    }
    async fn pull_image(
        &self,
        _: &super::registry::RegistryReference,
        _: tokio::sync::watch::Sender<String>,
    ) -> Result<ImageId, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::IncompatibleApi,
            "This connection does not support image pulls.",
        ))
    }
    async fn remove_image(&self, _: &str) -> Result<Vec<ImageRemovalRecord>, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::Unexpected,
            "This Docker connection does not support image removal.",
        ))
    }
    async fn volume_files(
        &self,
        _: &VolumeSummary,
        _: super::volume_files::Requests,
        _: &tokio_util::sync::CancellationToken,
    ) -> Result<(), GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::IncompatibleApi,
            "Volume reads are unavailable.",
        ))
    }

    async fn create_volume(
        &self,
        _: &crate::domain::NewVolume,
    ) -> Result<VolumeSummary, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::IncompatibleApi,
            "This connection does not support volume creation.",
        ))
    }
    async fn inspect_volume(&self, _: &VolumeName) -> Result<VolumeDetails, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::Unexpected,
            "This Docker connection does not support volume inspection.",
        ))
    }
    async fn remove_volume(&self, _: &VolumeName) -> Result<(), GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::Unexpected,
            "This Docker connection does not support volume removal.",
        ))
    }
    async fn container_files(
        &self,
        _: &ContainerId,
        _: &str,
    ) -> Result<super::container_files::Contents, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::IncompatibleApi,
            "Container file reads unavailable.",
        ))
    }
    async fn terminal(&self, _: &ContainerId, _: super::terminal::Session) -> Option<i64> {
        None
    }
    async fn inspect_container(&self, _: &ContainerId) -> Result<ContainerDetails, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::Unexpected,
            "This Docker connection does not support container inspection.",
        ))
    }
    async fn stream_logs(
        &self,
        _: &ContainerId,
        _: bool,
    ) -> Result<ContainerLogStream, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::Unexpected,
            "This Docker connection does not support container logs.",
        ))
    }
    /// Reopen after finite history without the container console's 500-line tail.
    async fn follow_logs_since(
        &self,
        _: &ContainerId,
        _: i32,
    ) -> Result<ContainerLogStream, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::Unexpected,
            "This Docker connection does not support project log follow.",
        ))
    }
    async fn sample_stats(&self, _: &ContainerId) -> Result<ContainerStatsSample, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::IncompatibleApi,
            "Container statistics sampling unavailable.",
        ))
    }
    async fn stream_stats(&self, _: &ContainerId) -> Result<ContainerStatsStream, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::Unexpected,
            "This Docker connection does not support container statistics.",
        ))
    }
    /// Create once. The caller retains the returned ID before requesting start.
    async fn create_container(
        &self,
        _: &crate::domain::run::ValidatedRun,
    ) -> Result<ContainerId, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::IncompatibleApi,
            "This connection does not support container creation.",
        ))
    }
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
    async fn restart_container(&self, _: &ContainerId) -> Result<(), GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::IncompatibleApi,
            "This Docker connection does not support restart.",
        ))
    }
    async fn remove_container(&self, _: &ContainerId) -> Result<(), GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::Unexpected,
            "This Docker connection does not support lifecycle actions.",
        ))
    }
    async fn change_network_link(
        &self,
        _: &crate::domain::NetworkLink,
    ) -> Result<(), GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::InvalidRequest,
            "This connection cannot change network attachments.",
        ))
    }
    async fn create_network(
        &self,
        _: &crate::domain::NewNetwork,
    ) -> Result<NetworkId, GatewayError> {
        Err(GatewayError::new(
            crate::domain::GatewayErrorKind::IncompatibleApi,
            "This connection does not support network creation.",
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
