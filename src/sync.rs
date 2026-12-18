mod project_logs;
mod row_stats;
use crate::domain::run::{RunOutcome, RunRequest};
use crate::domain::{ContainerId, DiskUsage, ProjectLogSelection, ProjectLogs, UsageState};
use crate::{
    docker::{
        ConnectedGateway, DockerGateway, DockerGatewayFactory, EndpointEnvironment,
        EndpointSettings, Preferences, SocketProbe, resolve_with_source,
    },
    domain::{
        ActionKind, ActionOutcome, ActionRequest, BatchActionResult, BatchOverall,
        ComposeProjectDeletionPlan, ComposeProjectName, ConfirmedNetworkTarget,
        ConnectionGeneration, ConnectionState, ContainerObservation, ContainerObservationEvent,
        ContainerSelection, DeletionOutcome, DeletionPhase, DeletionResourceKind,
        DeletionTargetResult, DockerEvent, EndpointSource, EngineEndpoint, EventCursor,
        GatewayError, GatewayErrorKind, ImageDetails, ImageId, ImageRemovalPlan,
        ImageRemovalResult, InventorySnapshot, NetworkId, NetworkSummary, ProjectDeletionOverall,
        ProjectDeletionResult, RecentEvents, ResourceCategoryKind, TargetActionResult,
        VolumeDetails, VolumeName, VolumeRemovalPlan, VolumeRemovalResult, belongs_to_project,
        build_deletion_plan, build_image_removal_plan, build_volume_removal_plan,
        container_requires_stop, project_member_ids,
    },
};
use futures_util::{StreamExt, stream};
use project_logs::{ProjectCommand, ProjectObserver};
pub use row_stats::RowStats;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{mpsc, oneshot, watch};
use tokio_util::sync::CancellationToken;

const EVENT_DEBOUNCE: Duration = Duration::from_millis(250);
const STATS_PRESENTATION_INTERVAL: Duration = Duration::from_millis(500);
const RECONNECT_BASE_DELAY: Duration = Duration::from_millis(500);
const RECONNECT_MAX_DELAY: Duration = Duration::from_secs(30);

#[derive(Clone, Debug)]
pub struct InventoryView {
    pub connection: ConnectionState,
    pub source: Option<EndpointSource>,
    pub endpoint: Option<EngineEndpoint>,
    pub snapshot: InventorySnapshot,
    pub disk_usage: UsageState,
    pub recent_events: Arc<RecentEvents>,
}

impl InventoryView {
    pub fn remote(&self) -> bool {
        self.source == Some(EndpointSource::Ssh)
    }

    pub fn engine_name(&self) -> String {
        match &self.endpoint {
            Some(EngineEndpoint::Ssh(profile)) => format!("SSH · {}", profile.identity()),
            _ if self.remote() => "Remote Engine".into(),
            _ => "Local Engine".into(),
        }
    }

    fn initial() -> Self {
        Self {
            connection: ConnectionState::Connecting,
            source: None,
            endpoint: None,
            snapshot: InventorySnapshot::loading(ConnectionGeneration::default()),
            disk_usage: UsageState::default(),
            recent_events: Arc::default(),
        }
    }
}

#[derive(Clone)]
pub struct InventoryStore {
    view: Arc<Mutex<InventoryView>>,
    sender: watch::Sender<InventoryView>,
}

impl Default for InventoryStore {
    fn default() -> Self {
        let initial = InventoryView::initial();
        let (sender, _) = watch::channel(initial.clone());
        Self {
            view: Arc::new(Mutex::new(initial)),
            sender,
        }
    }
}

impl InventoryStore {
    pub fn subscribe(&self) -> watch::Receiver<InventoryView> {
        self.sender.subscribe()
    }

    pub fn current(&self) -> InventoryView {
        match self.view.lock() {
            Ok(view) => view.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    fn update(&self, change: impl FnOnce(&mut InventoryView)) {
        let mut view = match self.view.lock() {
            Ok(view) => view,
            Err(poisoned) => poisoned.into_inner(),
        };
        change(&mut view);
        let _ = self.sender.send(view.clone());
    }

    fn begin_generation(
        &self,
        generation: ConnectionGeneration,
        source: EndpointSource,
        endpoint: &EngineEndpoint,
    ) {
        self.update(|view| {
            view.source = Some(source);
            view.endpoint = Some(endpoint.clone());
            view.connection = ConnectionState::Connecting;
            view.snapshot = InventorySnapshot::loading(generation);
            view.recent_events = Arc::default();
            view.disk_usage = UsageState::default();
        });
    }

    // Publish with the next debounced inventory update (or interruption), so a
    // busy event stream never clones a snapshot or wakes GTK per event.
    fn record_event(&self, generation: ConnectionGeneration, event: &DockerEvent) {
        let mut view = self
            .view
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if view.snapshot.generation == generation {
            Arc::make_mut(&mut view.recent_events).record(event);
        }
    }

    fn set_connected(&self, generation: ConnectionGeneration, info: crate::domain::ConnectionInfo) {
        self.update(|view| {
            if view.snapshot.generation == generation {
                view.connection = ConnectionState::Connected(info);
            }
        });
    }

    fn set_disconnected(&self, source: EndpointSource, error: GatewayError) {
        self.update(|view| {
            view.source = Some(source);
            view.endpoint = None;
            view.recent_events = Arc::default();
            view.disk_usage = UsageState::default();
            view.connection = ConnectionState::Disconnected(error);
        });
    }

    fn set_reconnecting(&self, error: GatewayError, attempt: u32) {
        self.update(|view| {
            view.disk_usage = UsageState::Stale;
            view.connection = ConnectionState::Reconnecting {
                last_error: error.clone(),
                attempt,
            };
            view.snapshot.containers.mark_stale(error.clone());
            view.snapshot.images.mark_stale(error.clone());
            view.snapshot.volumes.mark_stale(error.clone());
            view.snapshot.networks.mark_stale(error);
        });
    }
}

struct PreparedEndpoint {
    settings: EndpointSettings,
    source: EndpointSource,
    endpoint: EngineEndpoint,
    connected: ConnectedGateway,
    persist: Option<(Preferences, std::path::PathBuf)>,
    reply: oneshot::Sender<Result<ConnectionGeneration, GatewayError>>,
}

enum SyncCommand {
    ManualRefresh,
    OverviewOpened(ConnectionGeneration),
    Run(RunRequest, oneshot::Sender<RunOutcome>),
    Lifecycle(ActionRequest, oneshot::Sender<BatchActionResult>),
    InspectNetwork(
        ConnectionGeneration,
        NetworkId,
        oneshot::Sender<Result<NetworkSummary, GatewayError>>,
    ),
    RefreshImages(oneshot::Sender<()>),
    InspectImage(ImageId, oneshot::Sender<Result<ImageDetails, GatewayError>>),
    PrepareImageRemoval(
        ImageId,
        String,
        oneshot::Sender<Result<ImageRemovalPlan, GatewayError>>,
    ),
    RemoveImage(ImageRemovalPlan, oneshot::Sender<ImageRemovalResult>),
    ChangeNetworkLink(
        crate::domain::NetworkLink,
        oneshot::Sender<Result<(), GatewayError>>,
    ),
    CreateNetwork(
        crate::domain::NewNetwork,
        oneshot::Sender<Result<NetworkId, GatewayError>>,
    ),
    CreateVolume(
        crate::domain::NewVolume,
        oneshot::Sender<Result<crate::domain::VolumeSummary, GatewayError>>,
    ),
    InspectVolume(
        VolumeName,
        oneshot::Sender<Result<VolumeDetails, GatewayError>>,
    ),
    PrepareVolumeRemoval(
        VolumeName,
        oneshot::Sender<Result<VolumeRemovalPlan, GatewayError>>,
    ),
    RemoveVolume(VolumeRemovalPlan, oneshot::Sender<VolumeRemovalResult>),
    PrepareProjectDeletion(
        ComposeProjectName,
        oneshot::Sender<Result<ComposeProjectDeletionPlan, GatewayError>>,
    ),
    DeleteProject(
        ComposeProjectDeletionPlan,
        oneshot::Sender<ProjectDeletionResult>,
    ),
    RetryProjectNetworks(
        ComposeProjectDeletionPlan,
        Vec<ConfirmedNetworkTarget>,
        oneshot::Sender<ProjectDeletionResult>,
    ),
    ObserveProject(
        ProjectLogSelection,
        oneshot::Sender<watch::Receiver<ProjectLogs>>,
    ),
    ProjectLogControl(ProjectLogSelection, ProjectCommand),
    ObserveContainer(
        ContainerSelection,
        bool,
        bool,
        oneshot::Sender<Result<mpsc::Receiver<ContainerObservation>, GatewayError>>,
    ),
    CancelContainerObservation,
    SetEndpoint(Box<PreparedEndpoint>),
    Shutdown,
}

#[derive(Clone)]
pub struct SyncHandle {
    terminal_owner: Arc<tokio::sync::Mutex<()>>,
    volume_reader: Arc<tokio::sync::Mutex<()>>,
    image_writer: Arc<tokio::sync::Mutex<()>>,
    sessions: watch::Receiver<Option<row_stats::Session>>,
    pub row_stats: RowStats,
    commands: CommandSender,
    resolver: Arc<Synchronizer>,
    manual_refresh_pending: Arc<AtomicBool>,
    cancellation: CancellationToken,
}

#[derive(Clone)]
struct CommandSender {
    sender: mpsc::Sender<(Option<ConnectionGeneration>, SyncCommand)>,
    generation: Option<ConnectionGeneration>,
}

impl CommandSender {
    async fn send(&self, command: SyncCommand) -> Result<(), ()> {
        self.sender
            .send((self.generation, command))
            .await
            .map_err(|_| ())
    }
}

impl SyncHandle {
    /// # Errors
    /// Requires a fresh selection and a readable path on this connection.
    pub async fn container_files(
        &self,
        id: &ContainerId,
        path: &str,
        cancel: CancellationToken,
    ) -> Result<crate::docker::container_files::Contents, GatewayError> {
        let stale = || {
            GatewayError::new(
                GatewayErrorKind::DaemonUnavailable,
                "Refresh containers before reading files.",
            )
        };
        let mut sessions = self.sessions.clone();
        let (generation, gateway) = sessions.borrow_and_update().clone().ok_or_else(stale)?;
        let view = self.resolver.store.current();
        if self.commands.generation != Some(generation)
            || view.snapshot.generation != generation
            || !matches!(view.connection, ConnectionState::Connected(_))
            || !view
                .snapshot
                .category_is_fresh(ResourceCategoryKind::Containers)
            || !view.snapshot.containers.values.iter().any(|c| &c.id == id)
        {
            return Err(stale());
        }
        tokio::select! {
            biased;
            () = self.cancellation.cancelled() => Err(stale()),
            _ = sessions.changed() => Err(stale()),
            () = cancel.cancelled() => Err(GatewayError::new(GatewayErrorKind::Cancelled,"Read cancelled.")),
            () = tokio::time::sleep(Duration::from_secs(15)) => Err(GatewayError::new(GatewayErrorKind::Timeout,"Reading container files timed out. Try a more specific path.")),
            result = gateway.container_files(id,path) => result,
        }
    }

    /// Bind one keyboard and one display to the current connection only.
    pub async fn terminal(&self, id: ContainerId, session: crate::docker::terminal::Session) {
        use crate::docker::terminal::Event;
        let _owner = self.terminal_owner.lock().await;
        let mut sessions = self.sessions.clone();
        let Some((generation, gateway)) = sessions.borrow_and_update().clone() else {
            return;
        };
        let view = self.resolver.store.current();
        if self.commands.generation != Some(generation)
            || view.snapshot.generation != generation
            || !matches!(view.connection, ConnectionState::Connected(_))
            || !view
                .snapshot
                .category_is_fresh(ResourceCategoryKind::Containers)
            || !view
                .snapshot
                .containers
                .values
                .iter()
                .any(|c| c.id == id && c.state == crate::domain::ContainerState::Running)
            || self.cancellation.is_cancelled()
            || session.cancel.is_cancelled()
        {
            return;
        }
        let cancel = session.cancel.clone();
        let events = session.events.clone();
        let job = gateway.terminal(&id, session);
        tokio::pin!(job);
        let end = tokio::select! {
            biased;
            ()=self.cancellation.cancelled()=>None,
            _=sessions.changed()=>None,
            ()=cancel.cancelled()=>None,
            result=&mut job=>Some(result.map_or(Event::Unavailable,Event::Exited)),
        };
        if let Some(event) = end {
            tokio::select! {
                ()=self.cancellation.cancelled()=>(),
                _=events.send(event)=>(),
            }
        } else {
            cancel.cancel();
            let _ = tokio::time::timeout(Duration::from_secs(1), job).await;
        }
    }

    /// Stamp UI work before spawning it so queued operations cannot cross sessions.
    #[must_use]
    pub fn for_generation(&self, generation: ConnectionGeneration) -> Self {
        let mut handle = self.clone();
        handle.commands.generation = Some(generation);
        handle
    }

    /// Submit only on the current session. A retry never enters the create path.
    pub async fn run_container(&self, request: RunRequest) -> RunOutcome {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "The connection changed. Check Containers before trying again.",
        );
        let fallback = match &request {
            RunRequest::Create(_) => RunOutcome::CreateFailed(unavailable),
            RunRequest::RetryStart(id) => RunOutcome::StartFailed {
                id: id.clone(),
                error: unavailable,
            },
        };
        if self.commands.generation.is_none() {
            return fallback;
        }
        let (reply, result) = oneshot::channel();
        let _ = self.commands.send(SyncCommand::Run(request, reply)).await;
        result.await.unwrap_or(fallback)
    }

    pub fn cancel(&self) {
        self.cancellation.cancel();
    }

    /// # Errors
    /// Requires a live session, exclusive image writer and verified tag after refresh.
    pub async fn build_image(
        &self,
        request: crate::docker::build::Request,
        output: mpsc::Sender<crate::docker::build::Output>,
        cancel: CancellationToken,
    ) -> Result<ImageId, GatewayError> {
        let _writer = self
            .image_writer
            .try_lock()
            .map_err(|_| Self::image_busy())?;
        let mut sessions = self.sessions.clone();
        let (generation, gateway) = self.image_session(&mut sessions, None)?;
        let tag = request.tag().to_owned();
        let result = tokio::select! {
            biased;
            () = self.cancellation.cancelled() => return Err(Self::stale_images()),
            _ = sessions.changed() => return Err(Self::stale_images()),
            () = cancel.cancelled() => Err(GatewayError::new(GatewayErrorKind::Cancelled,
                "Build request canceled. Layers or a completed tag may remain.")),
            () = tokio::time::sleep(Duration::from_secs(1800)) => Err(GatewayError::new(
                GatewayErrorKind::Timeout, "Build timed out. Check local images.")),
            result = gateway.build_image(request, output) => result,
        };
        self.verify_image_write(generation, tag, result).await
    }

    /// # Errors
    /// The handle must be stamped for a live session with a fresh inventory.
    pub async fn pull_image(
        &self,
        target: &crate::docker::registry::RegistryReference,
        progress: watch::Sender<String>,
        cancel: CancellationToken,
    ) -> Result<ImageId, GatewayError> {
        let _writer = self
            .image_writer
            .try_lock()
            .map_err(|_| Self::image_busy())?;
        let mut sessions = self.sessions.clone();
        let (generation, gateway) = self.image_session(&mut sessions, None)?;
        // Keep slow transfers out of the inventory queue. Dropping the stream
        // cancels the client request, but the Engine may already have committed.
        let result = tokio::select! {
            biased;
            () = self.cancellation.cancelled() => return Err(Self::stale_images()),
            _ = sessions.changed() => return Err(Self::stale_images()),
            () = cancel.cancelled() => Err(GatewayError::new(GatewayErrorKind::Cancelled,"Pull cancelled. The Engine may retain downloaded layers or finish the tag.")),
            () = tokio::time::sleep(Duration::from_secs(900)) => Err(GatewayError::new(GatewayErrorKind::Timeout,"Pull timed out. Check local images.")),
            result = gateway.pull_image(target, progress) => result,
        };
        self.verify_image_write(generation, target.exact(), result)
            .await
    }

    /// # Errors
    /// Requires the reviewed local tag and an unused registry destination.
    pub async fn push_image(
        &self,
        source: &ImageId,
        target: &crate::docker::registry::RegistryReference,
        progress: watch::Sender<String>,
        cancel: CancellationToken,
    ) -> Result<String, GatewayError> {
        let _writer = self
            .image_writer
            .try_lock()
            .map_err(|_| Self::image_busy())?;
        let mut sessions = self.sessions.clone();
        let (generation, gateway) = self.image_session(&mut sessions, Some(source))?;
        let exact = target.exact();
        if !self
            .resolver
            .store
            .current()
            .snapshot
            .images
            .values
            .iter()
            .any(|image| &image.id == source && image.repository_tags.contains(&exact))
        {
            return Err(Self::stale_images());
        }
        let result = tokio::select! {
            biased;
            () = self.cancellation.cancelled() => return Err(Self::stale_images()),
            _ = sessions.changed() => return Err(Self::stale_images()),
            () = cancel.cancelled() => Err(GatewayError::new(GatewayErrorKind::Cancelled,"Push cancelled.")),
            () = tokio::time::sleep(Duration::from_secs(900)) => Err(GatewayError::new(GatewayErrorKind::Timeout,"Push timed out.")),
            result = gateway.push_image(source, target, progress) => result,
        };
        let refreshed = self
            .verify_image_write(generation, exact, result.clone().map(|_| source.clone()))
            .await;
        let digest = result?;
        refreshed.map_err(|_| {
            GatewayError::new(
                GatewayErrorKind::Unexpected,
                format!("Published {digest}. Could not confirm the local tag after refresh."),
            )
        })?;
        Ok(digest)
    }

    /// # Errors
    /// Requires a current source ID, an unused destination and verified inventory.
    pub async fn tag_image(
        &self,
        source: &ImageId,
        target: &crate::docker::registry::LocalTag,
    ) -> Result<(), GatewayError> {
        let _writer = self
            .image_writer
            .try_lock()
            .map_err(|_| Self::image_busy())?;
        let mut sessions = self.sessions.clone();
        let (generation, gateway) = self.image_session(&mut sessions, Some(source))?;
        let result = tokio::select! {
            biased;
            () = self.cancellation.cancelled() => return Err(Self::stale_images()),
            _ = sessions.changed() => return Err(Self::stale_images()),
            result = gateway.tag_image(source, target) => result.map(|()| source.clone()),
        };
        self.verify_image_write(generation, target.exact(), result)
            .await
            .map(|_| ())
    }

    fn image_busy() -> GatewayError {
        GatewayError::new(
            GatewayErrorKind::Conflict,
            "An image write is already in progress.",
        )
    }

    fn stale_images() -> GatewayError {
        GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Connection changed or inventory stale. Refresh and review again.",
        )
    }

    fn image_session(
        &self,
        sessions: &mut watch::Receiver<Option<row_stats::Session>>,
        source: Option<&ImageId>,
    ) -> Result<row_stats::Session, GatewayError> {
        let (generation, gateway) = sessions
            .borrow_and_update()
            .clone()
            .ok_or_else(Self::stale_images)?;
        let view = self.resolver.store.current();
        if self.commands.generation != Some(generation)
            || view.snapshot.generation != generation
            || source.is_some_and(|id| !view.snapshot.images.values.iter().any(|img| img.id == *id))
            || !matches!(view.connection, ConnectionState::Connected(_))
            || !view
                .snapshot
                .category_is_fresh(ResourceCategoryKind::Images)
        {
            return Err(Self::stale_images());
        }
        Ok((generation, gateway))
    }

    async fn verify_image_write(
        &self,
        generation: ConnectionGeneration,
        exact: String,
        result: Result<ImageId, GatewayError>,
    ) -> Result<ImageId, GatewayError> {
        let (reply, completed) = oneshot::channel();
        self.commands
            .send(SyncCommand::RefreshImages(reply))
            .await
            .map_err(|()| Self::stale_images())?;
        completed.await.map_err(|_| Self::stale_images())?;
        let id = result?;
        let snapshot = self.resolver.store.current().snapshot;
        if snapshot.generation != generation
            || !snapshot.category_is_fresh(ResourceCategoryKind::Images)
            || !snapshot
                .images
                .values
                .iter()
                .any(|img| img.id == id && img.repository_tags.contains(&exact))
        {
            return Err(GatewayError::new(
                GatewayErrorKind::Unexpected,
                "Request ended but the tag and ID were not confirmed in local inventory.",
            ));
        }
        Ok(id)
    }

    pub async fn overview_opened(&self, generation: ConnectionGeneration) {
        let _ = self
            .commands
            .send(SyncCommand::OverviewOpened(generation))
            .await;
    }

    pub async fn refresh(&self) {
        if !self.manual_refresh_pending.swap(true, Ordering::AcqRel)
            && self
                .commands
                .send(SyncCommand::ManualRefresh)
                .await
                .is_err()
        {
            self.manual_refresh_pending.store(false, Ordering::Release);
        }
    }

    async fn probe(
        &self,
        settings: &EndpointSettings,
    ) -> Result<(EndpointSource, EngineEndpoint, ConnectedGateway), GatewayError> {
        let (source, endpoint) = resolve_with_source(
            settings,
            &self.resolver.environment,
            self.resolver.probe.as_ref(),
        );
        let endpoint = endpoint?;
        let connected = self.resolver.factory.connect(&endpoint).await?;
        Ok((source, endpoint, connected))
    }

    /// # Errors
    /// Resolves and handshakes independently without starting inventory or event work.
    pub async fn test_endpoint(
        &self,
        settings: &EndpointSettings,
    ) -> Result<crate::domain::ConnectionInfo, GatewayError> {
        Ok(self.probe(settings).await?.2.info)
    }

    /// # Errors
    /// A failed probe or atomic write leaves the active gateway untouched.
    pub async fn apply_endpoint(
        &self,
        prefs: Preferences,
        path: Option<std::path::PathBuf>,
    ) -> Result<ConnectionGeneration, GatewayError> {
        let settings = prefs.endpoint();
        let (source, endpoint, connected) = self.probe(&settings).await?;
        let (reply, result) = oneshot::channel();
        let request = PreparedEndpoint {
            settings,
            source,
            endpoint,
            connected,
            persist: path.map(|p| (prefs, p)),
            reply,
        };
        let _ = self
            .commands
            .sender
            .send((None, SyncCommand::SetEndpoint(Box::new(request))))
            .await;
        result.await.unwrap_or_else(|_| {
            Err(GatewayError::new(
                GatewayErrorKind::Cancelled,
                "Could not switch the Engine connection.",
            ))
        })
    }

    pub async fn set_endpoint(&self, settings: EndpointSettings) {
        let _ = self
            .apply_endpoint(
                Preferences {
                    socket: settings.configured_unix_socket,
                    selected_ssh: settings.ssh.as_ref().map(|_| 0),
                    profiles: settings.ssh.into_iter().collect(),
                    ..Preferences::default()
                },
                None,
            )
            .await;
    }

    pub async fn perform(&self, request: ActionRequest) -> BatchActionResult {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Docker is not connected for this action.",
        );
        let fallback = BatchActionResult::unavailable(&request, &unavailable);
        if self.commands.generation.is_none() {
            return fallback;
        }
        let (response, receiver) = oneshot::channel();
        if self
            .commands
            .send(SyncCommand::Lifecycle(request, response))
            .await
            .is_err()
        {
            return fallback;
        }
        receiver.await.unwrap_or(fallback)
    }

    /// Inspects one network on the selected Engine.
    ///
    /// # Errors
    ///
    /// Returns an error if the connection changed or the network cannot be inspected.
    pub async fn inspect_network(
        &self,
        generation: ConnectionGeneration,
        id: NetworkId,
    ) -> Result<NetworkSummary, GatewayError> {
        let (response, receiver) = oneshot::channel();
        let _ = self
            .commands
            .send(SyncCommand::InspectNetwork(generation, id, response))
            .await;
        receiver.await.unwrap_or_else(|_| {
            Err(GatewayError::new(
                GatewayErrorKind::DaemonUnavailable,
                "Docker is not connected for network inspection.",
            ))
        })
    }

    /// Inspects one immutable local image identity.
    ///
    /// # Errors
    ///
    /// Returns an error when Docker is unavailable or the image disappeared.
    pub async fn inspect_image(&self, image_id: ImageId) -> Result<ImageDetails, GatewayError> {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Docker is not connected for image inspection.",
        );
        let (response, receiver) = oneshot::channel();
        if self
            .commands
            .send(SyncCommand::InspectImage(image_id, response))
            .await
            .is_err()
        {
            return Err(unavailable);
        }
        receiver.await.unwrap_or(Err(unavailable))
    }

    /// Refreshes image and container inventory and captures an exact removal plan.
    ///
    /// # Errors
    ///
    /// Returns an error when inventory is unavailable, the reference changed, or a
    /// running or stopped container is known to reference the image.
    pub async fn prepare_image_removal(
        &self,
        image_id: ImageId,
        exact_reference: String,
    ) -> Result<ImageRemovalPlan, GatewayError> {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Docker is not connected for image removal.",
        );
        let (response, receiver) = oneshot::channel();
        if self
            .commands
            .send(SyncCommand::PrepareImageRemoval(
                image_id,
                exact_reference,
                response,
            ))
            .await
            .is_err()
        {
            return Err(unavailable);
        }
        receiver.await.unwrap_or(Err(unavailable))
    }

    pub async fn remove_image(&self, plan: ImageRemovalPlan) -> ImageRemovalResult {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Docker is not connected for image removal.",
        );
        let fallback = ImageRemovalResult::unavailable(plan.clone(), unavailable);
        let (response, receiver) = oneshot::channel();
        if self
            .commands
            .send(SyncCommand::RemoveImage(plan, response))
            .await
            .is_err()
        {
            return fallback;
        }
        receiver.await.unwrap_or(fallback)
    }

    /// # Errors
    /// Requires a fresh, exact volume selection on this connection.
    pub async fn volume_files(
        &self,
        volume: &crate::domain::VolumeSummary,
        cancel: CancellationToken,
    ) -> Result<crate::docker::archive::Snapshot, GatewayError> {
        let stale = || {
            GatewayError::new(
                GatewayErrorKind::DaemonUnavailable,
                "Refresh volumes before reading files.",
            )
        };
        let _reader = self.volume_reader.try_lock().map_err(|_| {
            GatewayError::new(
                GatewayErrorKind::Conflict,
                "Another volume read is finishing. Try again shortly.",
            )
        })?;
        let mut sessions = self.sessions.clone();
        let (generation, gateway) = sessions.borrow_and_update().clone().ok_or_else(stale)?;
        let view = self.resolver.store.current();
        if self.commands.generation != Some(generation)
            || view.snapshot.generation != generation
            || !matches!(view.connection, ConnectionState::Connected(_))
            || !view
                .snapshot
                .category_is_fresh(ResourceCategoryKind::Volumes)
            || !view.snapshot.volumes.values.contains(volume)
        {
            return Err(stale());
        }
        let lifetime = cancel.child_token();
        let read = gateway.volume_files(volume, &lifetime);
        tokio::pin!(read);
        let reason = tokio::select! {
            biased;
            () = self.cancellation.cancelled() => stale(),
            _ = sessions.changed() => stale(),
            () = cancel.cancelled() => crate::docker::volume_files::cancelled(),
            () = tokio::time::sleep(Duration::from_secs(30)) => GatewayError::new(GatewayErrorKind::Timeout,"Reading volume files timed out."),
            result = &mut read => return result,
        };
        lifetime.cancel();
        if let Err(error) = read.await {
            if error.kind == GatewayErrorKind::Unexpected {
                return Err(error);
            }
        }
        Err(reason)
    }

    pub(crate) async fn finish_sessions(&self) {
        drop(self.volume_reader.lock().await);
        drop(self.terminal_owner.lock().await);
    }

    /// Applies a reviewed change once and refreshes both peers.
    ///
    /// # Errors
    /// Rejects stale sessions, changed peers and unverified outcomes.
    pub async fn change_network_link(
        &self,
        link: crate::domain::NetworkLink,
    ) -> Result<(), GatewayError> {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Connection changed. Review the attachment before trying again.",
        );
        if self.commands.generation.is_none() {
            return Err(unavailable);
        }
        let (reply, result) = oneshot::channel();
        let _ = self
            .commands
            .send(SyncCommand::ChangeNetworkLink(link, reply))
            .await;
        result.await.unwrap_or(Err(unavailable))
    }

    /// Creates a bridge and verifies the returned ID in current inventory.
    ///
    /// # Errors
    /// Rejects stale sessions, conflicting drafts or unconfirmed creation.
    pub async fn create_network(
        &self,
        request: crate::domain::NewNetwork,
    ) -> Result<NetworkId, GatewayError> {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Connection changed. Check Networks before trying again.",
        );
        if self.commands.generation.is_none() {
            return Err(unavailable);
        }
        let (reply, result) = oneshot::channel();
        let _ = self
            .commands
            .send(SyncCommand::CreateNetwork(request, reply))
            .await;
        result.await.unwrap_or(Err(unavailable))
    }

    /// Creates a local volume once and verifies its identity in refreshed inventory.
    ///
    /// # Errors
    /// Rejects stale sessions, duplicates and unverified outcomes.
    pub async fn create_volume(
        &self,
        request: crate::domain::NewVolume,
    ) -> Result<crate::domain::VolumeSummary, GatewayError> {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Connection changed. Check Volumes before trying again.",
        );
        if self.commands.generation.is_none() {
            return Err(unavailable);
        }
        let (reply, result) = oneshot::channel();
        let _ = self
            .commands
            .send(SyncCommand::CreateVolume(request, reply))
            .await;
        result.await.unwrap_or(Err(unavailable))
    }

    /// Inspects one exact Engine volume name.
    ///
    /// # Errors
    ///
    /// Returns an error when Docker is unavailable or the volume disappeared.
    pub async fn inspect_volume(
        &self,
        volume_name: VolumeName,
    ) -> Result<VolumeDetails, GatewayError> {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Docker is not connected for volume inspection.",
        );
        let (response, receiver) = oneshot::channel();
        if self
            .commands
            .send(SyncCommand::InspectVolume(volume_name, response))
            .await
            .is_err()
        {
            return Err(unavailable);
        }
        receiver.await.unwrap_or(Err(unavailable))
    }

    /// Refreshes volume and container inventory and captures an exact removal plan.
    ///
    /// # Errors
    ///
    /// Returns an error when inventory is unavailable, the volume disappeared, or a running or
    /// stopped container is attached to it.
    pub async fn prepare_volume_removal(
        &self,
        volume_name: VolumeName,
    ) -> Result<VolumeRemovalPlan, GatewayError> {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Docker is not connected for volume removal.",
        );
        let (response, receiver) = oneshot::channel();
        if self
            .commands
            .send(SyncCommand::PrepareVolumeRemoval(volume_name, response))
            .await
            .is_err()
        {
            return Err(unavailable);
        }
        receiver.await.unwrap_or(Err(unavailable))
    }

    pub async fn remove_volume(&self, plan: VolumeRemovalPlan) -> VolumeRemovalResult {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Docker is not connected for volume removal.",
        );
        let fallback = VolumeRemovalResult::unavailable(plan.clone(), unavailable);
        let (response, receiver) = oneshot::channel();
        if self
            .commands
            .send(SyncCommand::RemoveVolume(plan, response))
            .await
            .is_err()
        {
            return fallback;
        }
        receiver.await.unwrap_or(fallback)
    }

    /// Captures a fresh exact project-deletion plan without mutating Docker resources.
    ///
    /// # Errors
    ///
    /// Returns an error if Docker is unavailable or the required inventory is not current.
    pub async fn prepare_project_deletion(
        &self,
        project: ComposeProjectName,
    ) -> Result<ComposeProjectDeletionPlan, GatewayError> {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Docker is not connected for project deletion.",
        );
        let (response, receiver) = oneshot::channel();
        if self
            .commands
            .send(SyncCommand::PrepareProjectDeletion(project, response))
            .await
            .is_err()
        {
            return Err(unavailable);
        }
        receiver.await.unwrap_or(Err(unavailable))
    }

    pub async fn delete_project(&self, plan: ComposeProjectDeletionPlan) -> ProjectDeletionResult {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Docker is not connected for project deletion.",
        );
        let fallback = ProjectDeletionResult::unavailable(plan.clone(), &unavailable);
        let (response, receiver) = oneshot::channel();
        if self
            .commands
            .send(SyncCommand::DeleteProject(plan, response))
            .await
            .is_err()
        {
            return fallback;
        }
        receiver.await.unwrap_or(fallback)
    }

    pub async fn retry_project_networks(
        &self,
        plan: ComposeProjectDeletionPlan,
        targets: Vec<ConfirmedNetworkTarget>,
    ) -> ProjectDeletionResult {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Docker is not connected for project network cleanup.",
        );
        let fallback = ProjectDeletionResult::unavailable(plan.clone(), &unavailable);
        let (response, receiver) = oneshot::channel();
        if self
            .commands
            .send(SyncCommand::RetryProjectNetworks(plan, targets, response))
            .await
            .is_err()
        {
            return fallback;
        }
        receiver.await.unwrap_or(fallback)
    }

    /// Starts a project log owner. Dropping its receiver cancels all reads.
    /// # Errors
    /// Returns an error if the requested connection is no longer active.
    pub async fn observe_project_logs(
        &self,
        selection: ProjectLogSelection,
    ) -> Result<watch::Receiver<ProjectLogs>, GatewayError> {
        let (response, receiver) = oneshot::channel();
        let _ = self
            .commands
            .send(SyncCommand::ObserveProject(selection, response))
            .await;
        receiver.await.map_err(|_| {
            GatewayError::new(
                GatewayErrorKind::DaemonUnavailable,
                "Docker is not connected for project logs.",
            )
        })
    }

    pub async fn retry_project_log(&self, selection: ProjectLogSelection, id: ContainerId) {
        let _ = self
            .commands
            .send(SyncCommand::ProjectLogControl(
                selection,
                ProjectCommand::Retry(id),
            ))
            .await;
    }

    pub async fn clear_project_logs(&self, selection: ProjectLogSelection) {
        let _ = self
            .commands
            .send(SyncCommand::ProjectLogControl(
                selection,
                ProjectCommand::Clear,
            ))
            .await;
    }

    /// Opens observation work for exactly one selected container. Starting a new
    /// observation cancels the previous one at the synchronizer boundary.
    ///
    /// # Errors
    ///
    /// Returns an error when the synchronizer is unavailable or reconnecting.
    pub async fn observe_container(
        &self,
        selection: ContainerSelection,
        running: bool,
        follow_logs: bool,
    ) -> Result<mpsc::Receiver<ContainerObservation>, GatewayError> {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Docker is not connected for container inspection.",
        );
        let (response, receiver) = oneshot::channel();
        if self
            .commands
            .send(SyncCommand::ObserveContainer(
                selection,
                running,
                follow_logs,
                response,
            ))
            .await
            .is_err()
        {
            return Err(unavailable);
        }
        receiver.await.unwrap_or(Err(unavailable))
    }

    pub async fn cancel_container_observation(&self) {
        let _ = self
            .commands
            .send(SyncCommand::CancelContainerObservation)
            .await;
    }

    pub async fn shutdown(&self) {
        self.cancel();
        self.finish_sessions().await;
        let _ = self.commands.send(SyncCommand::Shutdown).await;
    }
}

pub struct Synchronizer {
    store: InventoryStore,
    factory: Arc<dyn DockerGatewayFactory>,
    environment: EndpointEnvironment,
    probe: Arc<dyn SocketProbe>,
}

impl Synchronizer {
    pub fn new(
        store: InventoryStore,
        factory: Arc<dyn DockerGatewayFactory>,
        environment: EndpointEnvironment,
        probe: Arc<dyn SocketProbe>,
    ) -> Self {
        Self {
            store,
            factory,
            environment,
            probe,
        }
    }

    pub fn start(self, initial_settings: EndpointSettings) -> SyncHandle {
        self.start_with_preferences(initial_settings, true)
    }

    pub fn start_with_preferences(
        self,
        initial_settings: EndpointSettings,
        auto_connect: bool,
    ) -> SyncHandle {
        let (sender, receiver) = mpsc::channel(16);
        let resolver = Arc::new(self);
        let cancellation = CancellationToken::new();
        let (row_stats, sampling_session) = row_stats::start(cancellation.clone());
        let handle = SyncHandle {
            volume_reader: Arc::default(),
            terminal_owner: Arc::default(),
            image_writer: Arc::default(),
            sessions: sampling_session.subscribe(),
            row_stats,
            commands: CommandSender {
                sender,
                generation: None,
            },
            resolver: resolver.clone(),
            manual_refresh_pending: Arc::new(AtomicBool::new(false)),
            cancellation: cancellation.clone(),
        };
        let runner = SyncRunner {
            sampling_session,
            synchronizer: resolver,
            prepared: None,
            receiver,
            cancellation,
            manual_refresh_pending: handle.manual_refresh_pending.clone(),
        };
        tokio::spawn(runner.run(initial_settings, auto_connect));
        handle
    }
}

struct SyncRunner {
    sampling_session: watch::Sender<Option<row_stats::Session>>,
    synchronizer: Arc<Synchronizer>,
    receiver: mpsc::Receiver<(Option<ConnectionGeneration>, SyncCommand)>,
    prepared: Option<Box<PreparedEndpoint>>,
    cancellation: CancellationToken,
    manual_refresh_pending: Arc<AtomicBool>,
}

// Owned by a single event loop. Dropping it aborts the pending Engine request
// on disconnect, endpoint change or shutdown. Expiry never starts another read.
#[derive(Default)]
struct UsageRead {
    requested: bool,
    pending: tokio::task::JoinSet<Option<DiskUsage>>,
    expiry: Option<std::pin::Pin<Box<tokio::time::Sleep>>>,
}

impl UsageRead {
    fn start(&mut self, store: &InventoryStore, gateway: &Arc<dyn DockerGateway>, explicit: bool) {
        if (!explicit && self.requested) || !self.pending.is_empty() {
            return;
        }
        self.requested = true;
        self.expiry = None;
        store.update(|view| view.disk_usage = UsageState::Loading);
        let gateway = gateway.clone();
        self.pending.spawn(async move {
            tokio::time::timeout(Duration::from_secs(15), gateway.disk_usage())
                .await
                .ok()?
                .ok()
        });
    }

    async fn changed(&mut self) -> UsageState {
        if let Some(expiry) = &mut self.expiry {
            expiry.await;
            self.expiry = None;
            UsageState::Stale
        } else if let Some(Ok(Some(data))) = self.pending.join_next().await {
            self.expiry = Some(Box::pin(tokio::time::sleep(Duration::from_secs(300))));
            UsageState::Measured(Arc::new(data))
        } else {
            UsageState::Unavailable
        }
    }
}

impl SyncRunner {
    // Serialize commits with mutations. Reuse the negotiated gateway, including
    // for discovery, so a change in filesystem state cannot redirect activation.
    fn stage(
        &mut self,
        mut request: Box<PreparedEndpoint>,
        settings: &mut EndpointSettings,
    ) -> bool {
        if request.reply.is_closed() {
            return false;
        }
        if let Some((prefs, path)) = request.persist.take() {
            if prefs.save(&path).is_err() {
                let _ = request.reply.send(Err(GatewayError::new(
                    GatewayErrorKind::Unexpected,
                    "Could not save settings. Check your configuration directory permissions.",
                )));
                return false;
            }
        }
        *settings = request.settings.clone();
        self.prepared = Some(request);
        true
    }

    async fn wait_for_connect(&mut self, settings: &mut EndpointSettings) -> bool {
        let (source, resolution) = resolve_with_source(
            settings,
            &self.synchronizer.environment,
            self.synchronizer.probe.as_ref(),
        );
        self.synchronizer.store.update(|view| {
            view.source = Some(source);
            view.endpoint = resolution.ok();
            let paused = GatewayError::new(
                GatewayErrorKind::Cancelled,
                "Automatic connection is off. Choose Connect in Settings.",
            );
            view.snapshot.containers.fail(paused.clone());
            view.snapshot.images.fail(paused.clone());
            view.snapshot.volumes.fail(paused.clone());
            view.snapshot.networks.fail(paused.clone());
            view.connection = ConnectionState::Disconnected(paused);
        });
        loop {
            tokio::select! {
                () = self.cancellation.cancelled() => return false,
                command = self.receiver.recv() => match command {
                    Some((_, SyncCommand::SetEndpoint(request))) => {
                        if self.stage(request, settings) { return true; }
                    }
                    Some((_, SyncCommand::ManualRefresh)) => self.manual_refresh_pending.store(false, Ordering::Release),
                    Some((_, SyncCommand::Shutdown)) | None => return false,
                    _ => {}
                }
            }
        }
    }

    async fn run(mut self, mut settings: EndpointSettings, auto_connect: bool) {
        if !auto_connect && !self.wait_for_connect(&mut settings).await {
            return;
        }
        let mut generation = ConnectionGeneration::default();
        let mut reconnect_attempt = 0_u32;

        loop {
            if self.cancellation.is_cancelled() {
                return;
            }

            generation = generation.next();
            let connected = if let Some(request) = self.prepared.take() {
                self.synchronizer.store.begin_generation(
                    generation,
                    request.source,
                    &request.endpoint,
                );
                let _ = request.reply.send(Ok(generation));
                request.connected
            } else {
                let (source, resolution) = resolve_with_source(
                    &settings,
                    &self.synchronizer.environment,
                    self.synchronizer.probe.as_ref(),
                );
                let endpoint = match resolution {
                    Ok(endpoint) => endpoint,
                    Err(error) => {
                        self.synchronizer.store.set_disconnected(source, error);
                        match self.wait_for_retry(&mut settings, reconnect_attempt).await {
                            RetryDecision::Retry => {
                                reconnect_attempt = reconnect_attempt.saturating_add(1);
                                continue;
                            }
                            RetryDecision::Shutdown => return,
                        }
                    }
                };

                // Keep the last snapshot and inspection visible during a failed
                // retry. A successful handshake starts a new generation.
                let store = &self.synchronizer.store;
                let retry =
                    reconnect_attempt > 0 && store.current().endpoint.as_ref() == Some(&endpoint);
                if !retry {
                    store.begin_generation(generation, source, &endpoint);
                }
                match self.synchronizer.factory.connect(&endpoint).await {
                    Ok(connected) => {
                        if retry {
                            store.begin_generation(generation, source, &endpoint);
                        }
                        connected
                    }
                    Err(error) => {
                        self.synchronizer
                            .store
                            .set_reconnecting(error.clone(), reconnect_attempt.saturating_add(1));
                        match self.wait_for_retry(&mut settings, reconnect_attempt).await {
                            RetryDecision::Retry => {
                                reconnect_attempt = reconnect_attempt.saturating_add(1);
                                continue;
                            }
                            RetryDecision::Shutdown => return,
                        }
                    }
                }
            };

            let cursor = EventCursor(before_snapshot_cursor());
            self.refresh_all(generation, connected.gateway.as_ref())
                .await;
            self.synchronizer
                .store
                .set_connected(generation, connected.info);

            match self
                .run_event_loop(generation, connected.gateway, cursor, &mut settings)
                .await
            {
                SessionDecision::Reconnect(error) => {
                    self.synchronizer.store.set_reconnecting(error, 1);
                    if matches!(
                        self.wait_for_retry(&mut settings, 0).await,
                        RetryDecision::Shutdown
                    ) {
                        return;
                    }
                    reconnect_attempt = 1;
                }
                SessionDecision::ChangedEndpoint => reconnect_attempt = 0,
                SessionDecision::Shutdown => return,
            }
        }
    }

    async fn wait_for_retry(
        &mut self,
        settings: &mut EndpointSettings,
        attempt: u32,
    ) -> RetryDecision {
        let delay = reconnect_delay(attempt);
        tokio::select! {
            () = self.cancellation.cancelled() => RetryDecision::Shutdown,
            command = self.receiver.recv() => self.command_to_retry(command.map(|(_,cmd)|cmd), settings),
            () = tokio::time::sleep(delay) => RetryDecision::Retry,
        }
    }

    fn command_to_retry(
        &mut self,
        command: Option<SyncCommand>,
        settings: &mut EndpointSettings,
    ) -> RetryDecision {
        match command {
            Some(SyncCommand::SetEndpoint(new_settings)) => {
                self.stage(new_settings, settings);
                RetryDecision::Retry
            }
            Some(SyncCommand::ManualRefresh) => {
                self.manual_refresh_pending.store(false, Ordering::Release);
                RetryDecision::Retry
            }
            Some(SyncCommand::Lifecycle(request, response)) => {
                let unavailable = GatewayError::new(
                    GatewayErrorKind::DaemonUnavailable,
                    "Docker is reconnecting; wait for a current inventory before acting.",
                );
                let _ = response.send(BatchActionResult::unavailable(&request, &unavailable));
                RetryDecision::Retry
            }
            Some(SyncCommand::InspectImage(_, response)) => {
                let _ = response.send(Err(GatewayError::new(
                    GatewayErrorKind::DaemonUnavailable,
                    "Docker is reconnecting; wait before inspecting an image.",
                )));
                RetryDecision::Retry
            }
            Some(SyncCommand::PrepareImageRemoval(_, _, response)) => {
                let _ = response.send(Err(GatewayError::new(
                    GatewayErrorKind::DaemonUnavailable,
                    "Docker is reconnecting; wait for current inventory before removing an image.",
                )));
                RetryDecision::Retry
            }
            Some(SyncCommand::RemoveImage(plan, response)) => {
                let error = GatewayError::new(
                    GatewayErrorKind::DaemonUnavailable,
                    "Docker reconnected after confirmation; review the image again before removing it.",
                );
                let _ = response.send(ImageRemovalResult::unavailable(plan, error));
                RetryDecision::Retry
            }
            Some(SyncCommand::InspectVolume(_, response)) => {
                let _ = response.send(Err(GatewayError::new(
                    GatewayErrorKind::DaemonUnavailable,
                    "Docker is reconnecting; wait before inspecting a volume.",
                )));
                RetryDecision::Retry
            }
            Some(SyncCommand::PrepareVolumeRemoval(_, response)) => {
                let _ = response.send(Err(GatewayError::new(
                    GatewayErrorKind::DaemonUnavailable,
                    "Docker is reconnecting; wait for current inventory before removing a volume.",
                )));
                RetryDecision::Retry
            }
            Some(SyncCommand::RemoveVolume(plan, response)) => {
                let error = GatewayError::new(
                    GatewayErrorKind::DaemonUnavailable,
                    "Docker reconnected after confirmation; review the volume again before removing it.",
                );
                let _ = response.send(VolumeRemovalResult::unavailable(plan, error));
                RetryDecision::Retry
            }
            Some(SyncCommand::PrepareProjectDeletion(_, response)) => {
                let _ = response.send(Err(GatewayError::new(
                    GatewayErrorKind::DaemonUnavailable,
                    "Docker is reconnecting; wait for a current inventory before deleting a project.",
                )));
                RetryDecision::Retry
            }
            Some(
                SyncCommand::DeleteProject(plan, response)
                | SyncCommand::RetryProjectNetworks(plan, _, response),
            ) => {
                let error = GatewayError::new(
                    GatewayErrorKind::DaemonUnavailable,
                    "Docker is reconnecting; wait for a current inventory before deleting a project.",
                );
                let _ = response.send(ProjectDeletionResult::unavailable(plan, &error));
                RetryDecision::Retry
            }
            Some(SyncCommand::ObserveContainer(_, _, _, response)) => {
                let _ = response.send(Err(GatewayError::new(
                    GatewayErrorKind::DaemonUnavailable,
                    "Docker is reconnecting; wait before inspecting a container.",
                )));
                RetryDecision::Retry
            }
            Some(
                SyncCommand::OverviewOpened(_)
                | SyncCommand::ChangeNetworkLink(..)
                | SyncCommand::CreateNetwork(..)
                | SyncCommand::CreateVolume(..)
                | SyncCommand::Run(..)
                | SyncCommand::RefreshImages(..)
                | SyncCommand::InspectNetwork(..)
                | SyncCommand::CancelContainerObservation
                | SyncCommand::ObserveProject(..)
                | SyncCommand::ProjectLogControl(..),
            ) => RetryDecision::Retry,
            Some(SyncCommand::Shutdown) | None => RetryDecision::Shutdown,
        }
    }

    async fn run_container(
        &self,
        generation: ConnectionGeneration,
        gateway: &dyn DockerGateway,
        request: RunRequest,
    ) -> RunOutcome {
        self.refresh_all(generation, gateway).await;
        let snapshot = self.synchronizer.store.current().snapshot;
        let id = match request {
            RunRequest::Create(run) => {
                let validated = match run.draft().validate(&snapshot) {
                    Ok(valid) => valid,
                    Err(error) => {
                        return RunOutcome::CreateFailed(GatewayError::new(
                            GatewayErrorKind::InvalidRequest,
                            error.message,
                        ));
                    }
                };
                match gateway.create_container(&validated).await {
                    Ok(id) => id,
                    Err(error) => return RunOutcome::CreateFailed(error),
                }
            }
            RunRequest::RetryStart(id) => {
                if !snapshot.category_is_fresh(ResourceCategoryKind::Containers)
                    || !snapshot.containers.values.iter().any(|c| c.id == id)
                {
                    return RunOutcome::StartFailed {
                        id,
                        error: GatewayError::new(
                            GatewayErrorKind::NotFound,
                            "The created container is missing from the current inventory.",
                        ),
                    };
                }
                id
            }
        };
        match gateway.start_container(&id).await {
            Ok(()) => RunOutcome::Started(id),
            Err(error) => RunOutcome::StartFailed {
                id,
                error: if error.kind == GatewayErrorKind::DaemonUnavailable {
                    GatewayError::new(error.kind, "Check the Engine connection, ports and mounts.")
                } else {
                    GatewayError::new(error.kind, error.safe_message)
                },
            },
        }
    }

    async fn refresh_all(&self, generation: ConnectionGeneration, gateway: &dyn DockerGateway) {
        self.synchronizer.store.update(|view| {
            if view.snapshot.generation == generation {
                view.snapshot.containers.begin_refresh();
                view.snapshot.images.begin_refresh();
                view.snapshot.volumes.begin_refresh();
                view.snapshot.networks.begin_refresh();
            }
        });

        let (containers, images, volumes, networks) = tokio::join!(
            gateway.list_containers(),
            gateway.list_images(),
            gateway.list_volumes(),
            gateway.list_networks(),
        );

        self.synchronizer.store.update(|view| {
            if view.snapshot.generation != generation {
                return;
            }
            apply_result(&mut view.snapshot.containers, containers);
            apply_result(&mut view.snapshot.images, images);
            apply_result(&mut view.snapshot.volumes, volumes);
            apply_result(&mut view.snapshot.networks, networks);
            view.snapshot.captured_at = SystemTime::now();
        });
    }

    async fn refresh_image_usage(
        &self,
        generation: ConnectionGeneration,
        gateway: &dyn DockerGateway,
    ) {
        self.refresh_category(generation, gateway, ResourceCategoryKind::Images)
            .await;
        self.refresh_category(generation, gateway, ResourceCategoryKind::Containers)
            .await;
        self.synchronizer.store.update(|view| {
            if view.snapshot.generation == generation {
                view.snapshot.captured_at = SystemTime::now();
            }
        });
    }

    async fn image_removal_plan(
        &self,
        generation: ConnectionGeneration,
        gateway: &dyn DockerGateway,
        id: &ImageId,
        reference: &str,
    ) -> Result<ImageRemovalPlan, GatewayError> {
        self.refresh_image_usage(generation, gateway).await;
        let snapshot = self.synchronizer.store.current().snapshot;
        build_image_removal_plan(
            generation,
            snapshot.captured_at,
            id,
            reference,
            &snapshot.images.values,
            snapshot.images.freshness,
            &snapshot.containers.values,
            snapshot.containers.freshness,
        )
    }

    async fn change_network_link(
        &self,
        generation: ConnectionGeneration,
        gateway: &dyn DockerGateway,
        link: &crate::domain::NetworkLink,
    ) -> Result<(), GatewayError> {
        let current = |snapshot: &InventorySnapshot| {
            snapshot.generation == generation
                && snapshot.category_is_fresh(ResourceCategoryKind::Networks)
                && snapshot.category_is_fresh(ResourceCategoryKind::Containers)
                && snapshot
                    .networks
                    .values
                    .iter()
                    .any(|net| net.id == link.network)
        };
        if !current(&self.synchronizer.store.current().snapshot) {
            return Err(crate::domain::NetworkLink::conflict());
        }
        let result = gateway.change_network_link(link).await;
        tokio::join!(
            self.refresh_category(generation, gateway, ResourceCategoryKind::Containers),
            self.refresh_category(generation, gateway, ResourceCategoryKind::Networks)
        );
        result?;
        let fresh = self.synchronizer.store.current().snapshot;
        if !current(&fresh) {
            return Err(crate::domain::NetworkLink::conflict());
        }
        let network = gateway.inspect_network(&link.network).await?;
        link.check(&network, &fresh.containers.values, true)
    }

    async fn create_network(
        &self,
        generation: ConnectionGeneration,
        gateway: &dyn DockerGateway,
        request: &crate::domain::NewNetwork,
    ) -> Result<NetworkId, GatewayError> {
        let snapshot = self.synchronizer.store.current().snapshot;
        if snapshot.generation != generation
            || !snapshot.category_is_fresh(ResourceCategoryKind::Networks)
        {
            return Err(GatewayError::new(
                GatewayErrorKind::InvalidRequest,
                "Refresh Networks before creating a network.",
            ));
        }
        request.check(&snapshot.networks.values)?;
        let result = gateway.create_network(request).await;
        self.refresh_category(generation, gateway, ResourceCategoryKind::Networks)
            .await;
        let id = result?;
        let fresh = self.synchronizer.store.current().snapshot;
        if fresh.generation != generation
            || !fresh.category_is_fresh(ResourceCategoryKind::Networks)
            || snapshot.networks.values.iter().any(|net| net.id == id)
            || !fresh
                .networks
                .values
                .iter()
                .any(|net| request.confirms(&id, net))
        {
            return Err(GatewayError::new(
                GatewayErrorKind::Conflict,
                format!(
                    "Docker returned {id} but refreshed inventory could not verify this network. Check Networks before retrying."
                ),
            ));
        }
        Ok(id)
    }

    async fn create_volume(
        &self,
        generation: ConnectionGeneration,
        gateway: &dyn DockerGateway,
        request: &crate::domain::NewVolume,
    ) -> Result<crate::domain::VolumeSummary, GatewayError> {
        let snapshot = self.synchronizer.store.current().snapshot;
        if snapshot.generation != generation
            || !snapshot.category_is_fresh(ResourceCategoryKind::Volumes)
        {
            return Err(GatewayError::new(
                GatewayErrorKind::InvalidRequest,
                "Refresh volumes before creating a new volume.",
            ));
        }
        if snapshot
            .volumes
            .values
            .iter()
            .any(|v| &v.name == request.name())
        {
            return Err(crate::domain::NewVolume::duplicate());
        }
        let result = gateway.create_volume(request).await;
        self.refresh_category(generation, gateway, ResourceCategoryKind::Volumes)
            .await;
        let created = result?;
        let snapshot = self.synchronizer.store.current().snapshot;
        if snapshot.generation != generation
            || !snapshot.category_is_fresh(ResourceCategoryKind::Volumes)
            || !snapshot.volumes.values.contains(&created)
        {
            return Err(GatewayError::new(
                GatewayErrorKind::Conflict,
                "Docker accepted the request but the refreshed list did not confirm the same volume. Check Volumes before retrying.",
            ));
        }
        Ok(created)
    }

    async fn refresh_category(
        &self,
        generation: ConnectionGeneration,
        gateway: &dyn DockerGateway,
        category: ResourceCategoryKind,
    ) {
        self.synchronizer.store.update(|view| {
            if view.snapshot.generation == generation {
                match category {
                    ResourceCategoryKind::Containers => view.snapshot.containers.begin_refresh(),
                    ResourceCategoryKind::Images => view.snapshot.images.begin_refresh(),
                    ResourceCategoryKind::Volumes => view.snapshot.volumes.begin_refresh(),
                    ResourceCategoryKind::Networks => view.snapshot.networks.begin_refresh(),
                }
            }
        });

        match category {
            ResourceCategoryKind::Containers => {
                let result = gateway.list_containers().await;
                self.synchronizer.store.update(|view| {
                    if view.snapshot.generation == generation {
                        apply_result(&mut view.snapshot.containers, result);
                    }
                });
            }
            ResourceCategoryKind::Images => {
                let result = gateway.list_images().await;
                self.synchronizer.store.update(|view| {
                    if view.snapshot.generation == generation {
                        apply_result(&mut view.snapshot.images, result);
                    }
                });
            }
            ResourceCategoryKind::Volumes => {
                let result = gateway.list_volumes().await;
                self.synchronizer.store.update(|view| {
                    if view.snapshot.generation == generation {
                        apply_result(&mut view.snapshot.volumes, result);
                    }
                });
            }
            ResourceCategoryKind::Networks => {
                let result = gateway.list_networks().await;
                self.synchronizer.store.update(|view| {
                    if view.snapshot.generation == generation {
                        apply_result(&mut view.snapshot.networks, result);
                    }
                });
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    async fn run_event_loop(
        &mut self,
        generation: ConnectionGeneration,
        gateway: Arc<dyn DockerGateway>,
        cursor: EventCursor,
        settings: &mut EndpointSettings,
    ) -> SessionDecision {
        let mut stream = match gateway.subscribe_events(Some(cursor)).await {
            Ok(stream) => stream,
            Err(error) => return SessionDecision::Reconnect(error),
        };
        let mut invalidated = BTreeSet::new();
        let mut debounce = None;

        let mut usage = UsageRead::default();
        self.sampling_session
            .send_replace(Some((generation, gateway.clone())));
        let mut project = ProjectObserver::default();
        let observation_lifetime = CancellationToken::new();
        let mut observation: Option<CancellationToken> = None;
        let decision = loop {
            tokio::select! {
                () = self.cancellation.cancelled() => break SessionDecision::Shutdown,
                state = usage.changed(), if usage.expiry.is_some() || !usage.pending.is_empty() => {
                    self.synchronizer.store.update(|view| view.disk_usage = state);
                }
                envelope = self.receiver.recv() => {
                    let Some((expected, command)) = envelope else { break SessionDecision::Shutdown };
                    if expected.is_some_and(|expected| expected != generation) {
                        if matches!(command, SyncCommand::ManualRefresh) {
                            self.manual_refresh_pending.store(false, Ordering::Release);
                        }
                        continue;
                    }
                    match command {
                        SyncCommand::OverviewOpened(expected) => {
                            if expected == generation {
                                usage.start(&self.synchronizer.store, &gateway, false);
                            }
                        }
                        SyncCommand::ManualRefresh => {
                            usage.start(&self.synchronizer.store, &gateway, true);
                            self.manual_refresh_pending.store(false, Ordering::Release);
                            self.refresh_all(generation, gateway.as_ref()).await;
                        }
                        SyncCommand::Run(request, response) => {
                            if !response.is_closed() {
                                let result = self.run_container(generation, gateway.as_ref(), request).await;
                                self.refresh_all(generation, gateway.as_ref()).await;
                                let _ = response.send(result);
                            }
                        }
                        SyncCommand::Lifecycle(request, response) => {
                            let restart = request.action == ActionKind::Restart;
                            let mut result = execute_action_request(
                                gateway.as_ref(),
                                request,
                                &self.cancellation,
                            ).await;
                            self.refresh_category(generation, gateway.as_ref(), ResourceCategoryKind::Containers).await;
                            if restart {
                                verify_restarts(&mut result, &self.synchronizer.store.current().snapshot);
                            }
                            let _ = response.send(result);
                        }
                        SyncCommand::InspectNetwork(expected, id, response) => {
                            if expected == generation {
                                let gateway = gateway.clone();
                                let lifetime = observation_lifetime.clone();
                                tokio::spawn(async move {
                                    tokio::select! {
                                        () = lifetime.cancelled() => {},
                                        result = gateway.inspect_network(&id) => {let _ = response.send(result);}
                                    }
                                });
                            }
                        }
                        SyncCommand::RefreshImages(reply) => {
                            self.refresh_category(generation, gateway.as_ref(), ResourceCategoryKind::Images).await;
                            let _ = reply.send(());
                        }
                        SyncCommand::InspectImage(image_id, response) => {
                            let _ = response.send(gateway.inspect_image(&image_id).await);
                        }
                        SyncCommand::PrepareImageRemoval(image_id, exact_reference, response) => {
                            let result = self.image_removal_plan(generation, gateway.as_ref(), &image_id, &exact_reference).await;
                            let _ = response.send(result);
                        }
                        SyncCommand::RemoveImage(plan, response) => {
                            // A tag may have moved or acquired a consumer while the dialog was open.
                            let result = match self.image_removal_plan(generation, gateway.as_ref(), &plan.image_id, &plan.exact_reference).await {
                                Ok(_) => {
                                    let result = execute_image_removal(gateway.as_ref(), plan, generation).await;
                                    self.refresh_image_usage(generation, gateway.as_ref()).await;
                                    result
                                }
                                Err(error) => ImageRemovalResult::unavailable(plan, error),
                            };
                            let _ = response.send(result);
                        }
                        SyncCommand::ChangeNetworkLink(link, response) => {
                            if !response.is_closed() {
                                let result = self.change_network_link(generation, gateway.as_ref(), &link).await;
                                let _ = response.send(result);
                            }
                        }
                        SyncCommand::CreateNetwork(request, response) => {
                            if !response.is_closed() {
                                let result = self.create_network(generation, gateway.as_ref(), &request).await;
                                let _ = response.send(result);
                            }
                        }
                        SyncCommand::CreateVolume(request, response) => {
                            if !response.is_closed() {
                                let result = self.create_volume(generation, gateway.as_ref(), &request).await;
                                let _ = response.send(result);
                            }
                        }
                        SyncCommand::InspectVolume(volume_name, response) => {
                            let _ = response.send(gateway.inspect_volume(&volume_name).await);
                        }
                        SyncCommand::PrepareVolumeRemoval(volume_name, response) => {
                            self.refresh_category(generation, gateway.as_ref(), ResourceCategoryKind::Volumes).await;
                            self.refresh_category(generation, gateway.as_ref(), ResourceCategoryKind::Containers).await;
                            self.synchronizer.store.update(|view| {
                                if view.snapshot.generation == generation {
                                    view.snapshot.captured_at = SystemTime::now();
                                }
                            });
                            let snapshot = self.synchronizer.store.current().snapshot;
                            let result = build_volume_removal_plan(
                                generation,
                                snapshot.captured_at,
                                &volume_name,
                                &snapshot.volumes.values,
                                snapshot.volumes.freshness,
                                &snapshot.containers.values,
                                snapshot.containers.freshness,
                            );
                            let _ = response.send(result);
                        }
                        SyncCommand::RemoveVolume(plan, response) => {
                            let result = execute_volume_removal(gateway.as_ref(), plan, generation).await;
                            self.refresh_category(generation, gateway.as_ref(), ResourceCategoryKind::Volumes).await;
                            self.refresh_category(generation, gateway.as_ref(), ResourceCategoryKind::Containers).await;
                            self.synchronizer.store.update(|view| {
                                if view.snapshot.generation == generation {
                                    view.snapshot.captured_at = SystemTime::now();
                                }
                            });
                            let _ = response.send(result);
                        }
                        SyncCommand::PrepareProjectDeletion(project, response) => {
                            self.refresh_all(generation, gateway.as_ref()).await;
                            let snapshot = self.synchronizer.store.current().snapshot;
                            let result = build_deletion_plan(
                                project,
                                generation,
                                snapshot.captured_at,
                                &snapshot.containers.values,
                                snapshot.containers.freshness,
                                &snapshot.networks.values,
                                snapshot.networks.freshness,
                            );
                            let _ = response.send(result);
                        }
                        SyncCommand::DeleteProject(plan, response) => {
                            let result = self.execute_project_deletion(generation, gateway.as_ref(), plan).await;
                            let _ = response.send(result);
                        }
                        SyncCommand::RetryProjectNetworks(plan, targets, response) => {
                            let result = self.retry_project_networks(generation, gateway.as_ref(), plan, targets).await;
                            let _ = response.send(result);
                        }
                        SyncCommand::ObserveProject(selection,response) => {
                            if selection.connection == generation && !response.is_closed() {
                                let updates=project.start(gateway.clone(), &self.synchronizer.store,selection).await;
                                let _=response.send(updates);
                            }
                        }
                        SyncCommand::ProjectLogControl(selection,command) => {
                            project.control(&selection,command).await;
                        }
                        SyncCommand::ObserveContainer(selection, running, follow_logs, response) => {
                            if let Some(previous) = observation.take() {
                                previous.cancel();
                            }
                            let cancellation = observation_lifetime.child_token();
                            let (updates, update_receiver) = mpsc::channel(256);
                            tokio::spawn(run_container_observation(
                                gateway.clone(),
                                selection,
                                running,
                                follow_logs,
                                updates,
                                cancellation.clone(),
                            ));
                            observation = Some(cancellation);
                            let _ = response.send(Ok(update_receiver));
                        }
                        SyncCommand::CancelContainerObservation => {
                            if let Some(previous) = observation.take() {
                                previous.cancel();
                            }
                        }
                        SyncCommand::SetEndpoint(new_settings) => {
                            if self.stage(new_settings, settings) { break SessionDecision::ChangedEndpoint; }
                        }
                        SyncCommand::Shutdown => break SessionDecision::Shutdown,
                    }
                },
                event = stream.next() => match event {
                    Some(Ok(event)) => {
                        if matches!(event.category, ResourceCategoryKind::Images | ResourceCategoryKind::Volumes)
                            && (usage.expiry.take().is_some() || !usage.pending.is_empty()) {
                            // A removed volume name can be reused during a slow measurement.
                            usage.pending = tokio::task::JoinSet::new();
                            self.synchronizer.store.update(|view| view.disk_usage = UsageState::Stale);
                        }
                        schedule_invalidation(&mut invalidated, &mut debounce, &event);
                        self.synchronizer.store.record_event(generation, &event);
                    }
                    Some(Err(error)) => break SessionDecision::Reconnect(error),
                    None => break SessionDecision::Reconnect(GatewayError::new(
                        GatewayErrorKind::StreamInterrupted,
                        "The Docker event stream ended.",
                    )),
                },
                () = async { if let Some(timer) = &mut debounce { timer.await; } }, if debounce.is_some() => {
                    debounce = None;
                    for category in std::mem::take(&mut invalidated) {
                        self.refresh_category(generation, gateway.as_ref(), category).await;
                    }
                }
            }
        };
        self.sampling_session.send_replace(None);
        observation_lifetime.cancel();
        project.stop().await;
        decision
    }

    #[allow(clippy::too_many_lines)]
    async fn execute_project_deletion(
        &self,
        generation: ConnectionGeneration,
        gateway: &dyn DockerGateway,
        plan: ComposeProjectDeletionPlan,
    ) -> ProjectDeletionResult {
        if plan.connection_generation != generation {
            let error = GatewayError::new(
                GatewayErrorKind::Conflict,
                "Docker reconnected after confirmation; review the project again before deleting it.",
            );
            return ProjectDeletionResult::unavailable(plan, &error);
        }

        self.refresh_all(generation, gateway).await;
        let initial = self.synchronizer.store.current().snapshot;
        if let Err(error) = deletion_inventory_error(&initial) {
            return ProjectDeletionResult::unavailable(plan, &error);
        }
        let mut result = project_result(plan);
        let mut current_by_id: BTreeMap<_, _> = initial
            .containers
            .values
            .iter()
            .map(|container| (container.id.clone(), container))
            .collect();

        result.current_phase = DeletionPhase::StopContainers;
        let mut stop_failed = false;
        let confirmed_containers = result.plan.containers.clone();
        for target in &confirmed_containers {
            if self.cancellation.is_cancelled() {
                record_cancelled_containers(&mut result, DeletionPhase::StopContainers, target);
                result.overall = ProjectDeletionOverall::Cancelled;
                set_summary(
                    &mut result,
                    "Project deletion was cancelled before the next Docker request.",
                );
                return result;
            }
            match current_by_id.get(&target.container_id) {
                None => result.target_results.push(container_result(
                    DeletionPhase::StopContainers,
                    target,
                    DeletionOutcome::AlreadyAbsent,
                    None,
                )),
                Some(container)
                    if !belongs_to_project(&container.labels, &result.plan.project_key) =>
                {
                    result.target_results.push(container_result(
                        DeletionPhase::StopContainers,
                        target,
                        DeletionOutcome::Skipped,
                        Some(GatewayError::new(
                            GatewayErrorKind::Conflict,
                            "A confirmed container no longer belongs to this Compose project.",
                        )),
                    ));
                    stop_failed = true;
                }
                Some(container) if !container_requires_stop(&container.state) => {
                    result.target_results.push(container_result(
                        DeletionPhase::StopContainers,
                        target,
                        DeletionOutcome::Skipped,
                        None,
                    ));
                }
                Some(_) => match gateway.stop_container(&target.container_id).await {
                    Ok(()) => result.target_results.push(container_result(
                        DeletionPhase::StopContainers,
                        target,
                        DeletionOutcome::Succeeded,
                        None,
                    )),
                    Err(error) if error.kind == GatewayErrorKind::NotFound => {
                        result.target_results.push(container_result(
                            DeletionPhase::StopContainers,
                            target,
                            DeletionOutcome::AlreadyAbsent,
                            None,
                        ));
                    }
                    Err(error) => {
                        result.target_results.push(container_result(
                            DeletionPhase::StopContainers,
                            target,
                            DeletionOutcome::Failed,
                            Some(error),
                        ));
                        stop_failed = true;
                    }
                },
            }
        }
        if stop_failed {
            result.overall = ProjectDeletionOverall::CompletedWithErrors;
            set_summary(
                &mut result,
                "No containers or networks were removed because stopping the project did not complete.",
            );
            return result;
        }

        self.refresh_all(generation, gateway).await;
        let after_stop = self.synchronizer.store.current().snapshot;
        if let Err(error) = deletion_inventory_error(&after_stop) {
            return finish_with_refresh_error(result, &error);
        }
        result.current_phase = DeletionPhase::RevalidateMembership;
        let planned_ids: BTreeSet<_> = result
            .plan
            .containers
            .iter()
            .map(|target| target.container_id.clone())
            .collect();
        let actual_ids =
            project_member_ids(&after_stop.containers.values, &result.plan.project_key);
        if actual_ids.iter().any(|id| !planned_ids.contains(id)) {
            result.overall = ProjectDeletionOverall::ReconciliationRequired;
            set_summary(
                &mut result,
                "New unconfirmed project containers were discovered; review the project again before deleting it.",
            );
            return result;
        }

        current_by_id = after_stop
            .containers
            .values
            .iter()
            .map(|container| (container.id.clone(), container))
            .collect();
        result.current_phase = DeletionPhase::RemoveContainers;
        let mut removal_failed = false;
        for target in &confirmed_containers {
            if self.cancellation.is_cancelled() {
                record_cancelled_containers(&mut result, DeletionPhase::RemoveContainers, target);
                result.overall = ProjectDeletionOverall::Cancelled;
                set_summary(
                    &mut result,
                    "Project deletion was cancelled before the next Docker request.",
                );
                return result;
            }
            match current_by_id.get(&target.container_id) {
                None => result.target_results.push(container_result(
                    DeletionPhase::RemoveContainers,
                    target,
                    DeletionOutcome::AlreadyAbsent,
                    None,
                )),
                Some(container)
                    if !belongs_to_project(&container.labels, &result.plan.project_key) =>
                {
                    result.target_results.push(container_result(
                        DeletionPhase::RemoveContainers,
                        target,
                        DeletionOutcome::Skipped,
                        Some(GatewayError::new(
                            GatewayErrorKind::Conflict,
                            "A confirmed container no longer belongs to this Compose project.",
                        )),
                    ));
                    removal_failed = true;
                }
                Some(_) => match gateway.remove_container(&target.container_id).await {
                    Ok(()) => result.target_results.push(container_result(
                        DeletionPhase::RemoveContainers,
                        target,
                        DeletionOutcome::Succeeded,
                        None,
                    )),
                    Err(error) if error.kind == GatewayErrorKind::NotFound => {
                        result.target_results.push(container_result(
                            DeletionPhase::RemoveContainers,
                            target,
                            DeletionOutcome::AlreadyAbsent,
                            None,
                        ));
                    }
                    Err(error) => {
                        result.target_results.push(container_result(
                            DeletionPhase::RemoveContainers,
                            target,
                            DeletionOutcome::Failed,
                            Some(error),
                        ));
                        removal_failed = true;
                    }
                },
            }
        }

        self.refresh_all(generation, gateway).await;
        let after_removal = self.synchronizer.store.current().snapshot;
        if let Err(error) = deletion_inventory_error(&after_removal) {
            return finish_with_refresh_error(result, &error);
        }
        result.current_phase = DeletionPhase::VerifyContainersAbsent;
        if removal_failed
            || !project_member_ids(&after_removal.containers.values, &result.plan.project_key)
                .is_empty()
        {
            result.overall = ProjectDeletionOverall::CompletedWithErrors;
            set_summary(
                &mut result,
                "Compose networks were preserved because project containers remain or could not be removed.",
            );
            return result;
        }

        self.remove_confirmed_networks(generation, gateway, result)
            .await
    }

    async fn retry_project_networks(
        &self,
        generation: ConnectionGeneration,
        gateway: &dyn DockerGateway,
        plan: ComposeProjectDeletionPlan,
        targets: Vec<ConfirmedNetworkTarget>,
    ) -> ProjectDeletionResult {
        let confirmed: BTreeSet<_> = plan
            .networks
            .iter()
            .map(|target| target.network_id.clone())
            .collect();
        let retry_targets: Vec<_> = targets
            .into_iter()
            .filter(|target| confirmed.contains(&target.network_id))
            .collect();
        if retry_targets.is_empty() {
            let error = GatewayError::new(
                GatewayErrorKind::InvalidRequest,
                "No confirmed Compose networks are available for retry.",
            );
            return ProjectDeletionResult::unavailable(plan, &error);
        }
        if plan.connection_generation != generation {
            let error = GatewayError::new(
                GatewayErrorKind::Conflict,
                "Docker reconnected after confirmation; review the project again before retrying network cleanup.",
            );
            return ProjectDeletionResult::unavailable(plan, &error);
        }
        self.refresh_all(generation, gateway).await;
        let snapshot = self.synchronizer.store.current().snapshot;
        if let Err(error) = deletion_inventory_error(&snapshot) {
            return ProjectDeletionResult::unavailable(plan, &error);
        }
        let mut result = project_result(plan);
        if !project_member_ids(&snapshot.containers.values, &result.plan.project_key).is_empty() {
            result.overall = ProjectDeletionOverall::ReconciliationRequired;
            set_summary(
                &mut result,
                "Compose networks were not retried because project containers are present.",
            );
            return result;
        }
        self.remove_network_targets(generation, gateway, result, retry_targets)
            .await
    }

    async fn remove_confirmed_networks(
        &self,
        generation: ConnectionGeneration,
        gateway: &dyn DockerGateway,
        result: ProjectDeletionResult,
    ) -> ProjectDeletionResult {
        let targets = result.plan.networks.clone();
        self.remove_network_targets(generation, gateway, result, targets)
            .await
    }

    async fn remove_network_targets(
        &self,
        generation: ConnectionGeneration,
        gateway: &dyn DockerGateway,
        mut result: ProjectDeletionResult,
        targets: Vec<ConfirmedNetworkTarget>,
    ) -> ProjectDeletionResult {
        result.current_phase = DeletionPhase::RemoveNetworks;
        for target in &targets {
            if self.cancellation.is_cancelled() {
                result.target_results.push(network_result(
                    DeletionPhase::RemoveNetworks,
                    target,
                    DeletionOutcome::Cancelled,
                    Some(GatewayError::new(
                        GatewayErrorKind::Cancelled,
                        "The Docker action was cancelled.",
                    )),
                ));
                result.overall = ProjectDeletionOverall::Cancelled;
                set_summary(
                    &mut result,
                    "Project deletion was cancelled before the next Docker request.",
                );
                return result;
            }
            match gateway.inspect_network(&target.network_id).await {
                Err(error) if error.kind == GatewayErrorKind::NotFound => {
                    result.target_results.push(network_result(
                        DeletionPhase::RemoveNetworks,
                        target,
                        DeletionOutcome::AlreadyAbsent,
                        None,
                    ));
                }
                Err(error) => {
                    result.target_results.push(network_result(
                        DeletionPhase::RemoveNetworks,
                        target,
                        DeletionOutcome::Failed,
                        Some(error),
                    ));
                    result.remaining_retry_targets.push(target.clone());
                }
                Ok(network) if !belongs_to_project(&network.labels, &result.plan.project_key) => {
                    result.target_results.push(network_result(
                        DeletionPhase::RemoveNetworks,
                        target,
                        DeletionOutcome::Skipped,
                        Some(GatewayError::new(
                            GatewayErrorKind::Conflict,
                            "The confirmed network no longer carries this Compose project label.",
                        )),
                    ));
                }
                Ok(_) => match gateway.remove_network(&target.network_id).await {
                    Ok(()) => result.target_results.push(network_result(
                        DeletionPhase::RemoveNetworks,
                        target,
                        DeletionOutcome::Succeeded,
                        None,
                    )),
                    Err(error) if error.kind == GatewayErrorKind::NotFound => {
                        result.target_results.push(network_result(
                            DeletionPhase::RemoveNetworks,
                            target,
                            DeletionOutcome::AlreadyAbsent,
                            None,
                        ));
                    }
                    Err(error) => {
                        result.target_results.push(network_result(
                            DeletionPhase::RemoveNetworks,
                            target,
                            DeletionOutcome::Failed,
                            Some(error),
                        ));
                        result.remaining_retry_targets.push(target.clone());
                    }
                },
            }
        }
        self.refresh_all(generation, gateway).await;
        result.current_phase = DeletionPhase::Complete;
        if result.remaining_retry_targets.is_empty()
            && !result
                .target_results
                .iter()
                .any(|target| target.outcome == DeletionOutcome::Failed)
        {
            result.overall = ProjectDeletionOverall::Succeeded;
            set_summary(
                &mut result,
                "Compose project containers and confirmed Compose networks were removed. Volumes, images, and external or unlabelled networks were preserved.",
            );
        } else {
            result.overall = ProjectDeletionOverall::CompletedWithErrors;
            set_summary(
                &mut result,
                "Project containers were removed, but one or more confirmed Compose networks need attention.",
            );
        }
        result
    }
}

async fn run_container_observation(
    gateway: Arc<dyn DockerGateway>,
    selection: ContainerSelection,
    running: bool,
    follow_logs: bool,
    sender: mpsc::Sender<ContainerObservation>,
    cancellation: CancellationToken,
) {
    let details_selection = selection.clone();
    let details_sender = sender.clone();
    let details_gateway = gateway.clone();
    let details_cancellation = cancellation.clone();
    let details = async move {
        let details = tokio::select! {
            () = details_cancellation.cancelled() => return,
            result = details_gateway.inspect_container(&details_selection.container_id) => result,
        };
        send_observation(
            &details_sender,
            ContainerObservation {
                selection: details_selection,
                event: ContainerObservationEvent::Details(details),
            },
            &details_cancellation,
        )
        .await;
    };

    let logs = run_log_observation(
        gateway.clone(),
        selection.clone(),
        follow_logs,
        sender.clone(),
        cancellation.clone(),
    );
    let stats = async move {
        if running {
            run_stats_observation(gateway, selection, sender, cancellation).await;
        }
    };
    tokio::join!(details, logs, stats);
}

async fn run_log_observation(
    gateway: Arc<dyn DockerGateway>,
    selection: ContainerSelection,
    follow: bool,
    sender: mpsc::Sender<ContainerObservation>,
    cancellation: CancellationToken,
) {
    let stream = tokio::select! {
        () = cancellation.cancelled() => return,
        result = gateway.stream_logs(&selection.container_id, follow) => result,
    };
    let Ok(mut stream) = stream else {
        let Err(error) = stream else { return };
        let _ = send_observation(
            &sender,
            ContainerObservation {
                selection,
                event: ContainerObservationEvent::Log(Err(error)),
            },
            &cancellation,
        )
        .await;
        return;
    };
    loop {
        let next = tokio::select! {
            () = cancellation.cancelled() => return,
            next = stream.next() => next,
        };
        if let Some(record) = next {
            if !send_observation(
                &sender,
                ContainerObservation {
                    selection: selection.clone(),
                    event: ContainerObservationEvent::Log(record),
                },
                &cancellation,
            )
            .await
            {
                return;
            }
        } else {
            let _ = send_observation(
                &sender,
                ContainerObservation {
                    selection,
                    event: ContainerObservationEvent::LogsEnded,
                },
                &cancellation,
            )
            .await;
            return;
        }
    }
}

async fn run_stats_observation(
    gateway: Arc<dyn DockerGateway>,
    selection: ContainerSelection,
    sender: mpsc::Sender<ContainerObservation>,
    cancellation: CancellationToken,
) {
    let stream = tokio::select! {
        () = cancellation.cancelled() => return,
        result = gateway.stream_stats(&selection.container_id) => result,
    };
    let end = match stream {
        Ok(stream) => collect_stats(stream, &selection, &sender, &cancellation).await,
        Err(error) => Some(ContainerObservationEvent::Stats(Err(error))),
    };
    if let Some(event) = end {
        send_observation(
            &sender,
            ContainerObservation { selection, event },
            &cancellation,
        )
        .await;
    }
}

async fn collect_stats(
    mut stream: crate::docker::ContainerStatsStream,
    selection: &ContainerSelection,
    sender: &mpsc::Sender<ContainerObservation>,
    cancellation: &CancellationToken,
) -> Option<ContainerObservationEvent> {
    let mut history = Arc::new(crate::domain::StatsHistory::default());
    let mut next_render = tokio::time::Instant::now();
    let mut changed = false;
    loop {
        // Drain every sample, even during the presentation cooldown. Flush
        // the last pending point on EOF or error before reporting the end.
        let end = tokio::select! {
            biased;
            () = cancellation.cancelled() => return None,
            () = tokio::time::sleep_until(next_render), if changed => None,
            next = stream.next() => match next {
                Some(Ok(sample)) => {
                    Arc::make_mut(&mut history).push(sample);
                    changed = true;
                    if tokio::time::Instant::now() < next_render {
                        continue;
                    }
                    None
                }
                Some(Err(error)) => Some(ContainerObservationEvent::Stats(Err(error))),
                None => Some(ContainerObservationEvent::StatsEnded),
            }
        };
        if changed {
            let update = ContainerObservation {
                selection: selection.clone(),
                event: ContainerObservationEvent::Stats(Ok(history.clone())),
            };
            if !send_observation(sender, update, cancellation).await {
                return None;
            }
            next_render = tokio::time::Instant::now() + STATS_PRESENTATION_INTERVAL;
            changed = false;
        }
        if end.is_some() {
            return end;
        }
    }
}

async fn send_observation(
    sender: &mpsc::Sender<ContainerObservation>,
    observation: ContainerObservation,
    cancellation: &CancellationToken,
) -> bool {
    tokio::select! {
        () = cancellation.cancelled() => false,
        result = sender.send(observation) => result.is_ok(),
    }
}

fn deletion_inventory_error(snapshot: &InventorySnapshot) -> Result<(), GatewayError> {
    if snapshot.category_is_fresh(ResourceCategoryKind::Containers)
        && snapshot.category_is_fresh(ResourceCategoryKind::Networks)
    {
        Ok(())
    } else {
        Err(GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "A current container and network inventory is required before deleting a project.",
        ))
    }
}

fn project_result(plan: ComposeProjectDeletionPlan) -> ProjectDeletionResult {
    ProjectDeletionResult {
        plan,
        current_phase: DeletionPhase::Refresh,
        target_results: Vec::new(),
        overall: ProjectDeletionOverall::CompletedWithErrors,
        remaining_retry_targets: Vec::new(),
        summary: String::new(),
    }
}

fn finish_with_refresh_error(
    mut result: ProjectDeletionResult,
    error: &GatewayError,
) -> ProjectDeletionResult {
    result.overall = ProjectDeletionOverall::CompletedWithErrors;
    result.summary = error.safe_message.to_string();
    result
}

fn set_summary(result: &mut ProjectDeletionResult, summary: &str) {
    result.summary.clear();
    result.summary.push_str(summary);
}

fn container_result(
    phase: DeletionPhase,
    target: &crate::domain::ConfirmedContainerTarget,
    outcome: DeletionOutcome,
    error: Option<GatewayError>,
) -> DeletionTargetResult {
    DeletionTargetResult {
        phase,
        resource_kind: DeletionResourceKind::Container,
        resource_id: target.container_id.as_str().to_owned(),
        display_name: target.display_name.clone(),
        outcome,
        error,
    }
}

fn record_cancelled_containers(
    result: &mut ProjectDeletionResult,
    phase: DeletionPhase,
    target: &crate::domain::ConfirmedContainerTarget,
) {
    result.target_results.push(container_result(
        phase,
        target,
        DeletionOutcome::Cancelled,
        Some(GatewayError::new(
            GatewayErrorKind::Cancelled,
            "The Docker action was cancelled.",
        )),
    ));
}

fn network_result(
    phase: DeletionPhase,
    target: &ConfirmedNetworkTarget,
    outcome: DeletionOutcome,
    error: Option<GatewayError>,
) -> DeletionTargetResult {
    DeletionTargetResult {
        phase,
        resource_kind: DeletionResourceKind::Network,
        resource_id: target.network_id.as_str().to_owned(),
        display_name: target.display_name.clone(),
        outcome,
        error,
    }
}

enum RetryDecision {
    Retry,
    Shutdown,
}

enum SessionDecision {
    Reconnect(GatewayError),
    ChangedEndpoint,
    Shutdown,
}

const MAX_ACTION_CONCURRENCY: usize = 4;

async fn restart_running(
    gateway: &dyn DockerGateway,
    id: &ContainerId,
    cancellation: &CancellationToken,
) -> Result<(), GatewayError> {
    let before = gateway.inspect_container(id).await?;
    if before.id != *id
        || before.state.status.as_deref() != Some("running")
        || before.state.started_at.is_none()
    {
        return Err(GatewayError::new(
            GatewayErrorKind::InvalidRequest,
            "Restart requires a currently running container with a known start time.",
        ));
    }
    if cancellation.is_cancelled() {
        return Err(GatewayError::new(
            GatewayErrorKind::Cancelled,
            "Restart cancelled before submission.",
        ));
    }
    gateway.restart_container(id).await?;
    let after = gateway.inspect_container(id).await?;
    if after.id != *id
        || after.state.status.as_deref() != Some("running")
        || after.state.started_at.is_none()
        || after.state.started_at == before.state.started_at
    {
        return Err(GatewayError::new(
            GatewayErrorKind::Unexpected,
            "Docker did not confirm a new running instance. Check the container state.",
        ));
    }
    Ok(())
}

fn verify_restarts(result: &mut BatchActionResult, snapshot: &InventorySnapshot) {
    for target in &mut result.targets {
        if target.outcome == ActionOutcome::Succeeded
            && (!snapshot.category_is_fresh(ResourceCategoryKind::Containers)
                || !snapshot.containers.values.iter().any(|c| {
                    c.id == target.container_id && c.state == crate::domain::ContainerState::Running
                }))
        {
            target.outcome = ActionOutcome::Failed;
            target.error = Some(GatewayError::new(
                GatewayErrorKind::Unexpected,
                "The refreshed inventory could not confirm this container is running.",
            ));
            if result.overall == BatchOverall::Success {
                result.overall = BatchOverall::CompletedWithErrors;
            }
        }
    }
}

async fn execute_action_request(
    gateway: &dyn DockerGateway,
    request: ActionRequest,
    cancellation: &CancellationToken,
) -> BatchActionResult {
    let requested_at = SystemTime::now();
    if request.targets.is_empty() {
        return BatchActionResult {
            requested_at,
            completed_at: SystemTime::now(),
            targets: Vec::new(),
            overall: BatchOverall::CompletedWithErrors,
        };
    }

    let action = request.action;
    let mut indexed_results = stream::iter(request.targets.into_iter().enumerate().map(
        |(index, target)| async move {
            if cancellation.is_cancelled() {
                return (
                    index,
                    TargetActionResult {
                        container_id: target.container_id,
                        display_name: target.display_name,
                        action,
                        outcome: ActionOutcome::Cancelled,
                        error: Some(GatewayError::new(
                            GatewayErrorKind::Cancelled,
                            "The Docker action was cancelled.",
                        )),
                    },
                );
            }
            let result = match action {
                ActionKind::Start => gateway.start_container(&target.container_id).await,
                ActionKind::Stop => gateway.stop_container(&target.container_id).await,
                ActionKind::Restart => {
                    restart_running(gateway, &target.container_id, cancellation).await
                }
                ActionKind::Remove => gateway.remove_container(&target.container_id).await,
            };
            let result = match result {
                Ok(()) => TargetActionResult {
                    container_id: target.container_id,
                    display_name: target.display_name,
                    action,
                    outcome: ActionOutcome::Succeeded,
                    error: None,
                },
                Err(error) if error.kind == GatewayErrorKind::Cancelled => TargetActionResult {
                    container_id: target.container_id,
                    display_name: target.display_name,
                    action,
                    outcome: ActionOutcome::Cancelled,
                    error: Some(error),
                },
                Err(error) => TargetActionResult {
                    container_id: target.container_id,
                    display_name: target.display_name,
                    action,
                    outcome: ActionOutcome::Failed,
                    error: Some(error),
                },
            };
            (index, result)
        },
    ))
    .buffer_unordered(MAX_ACTION_CONCURRENCY)
    .collect::<Vec<_>>()
    .await;
    indexed_results.sort_by_key(|(index, _)| *index);
    let results: Vec<_> = indexed_results
        .into_iter()
        .map(|(_, result)| result)
        .collect();
    let overall = if results
        .iter()
        .any(|result| matches!(result.outcome, ActionOutcome::Cancelled))
    {
        BatchOverall::Cancelled
    } else if results
        .iter()
        .all(|result| matches!(result.outcome, ActionOutcome::Succeeded))
    {
        BatchOverall::Success
    } else {
        BatchOverall::CompletedWithErrors
    };
    BatchActionResult {
        requested_at,
        completed_at: SystemTime::now(),
        targets: results,
        overall,
    }
}

async fn execute_image_removal(
    gateway: &dyn DockerGateway,
    plan: ImageRemovalPlan,
    generation: ConnectionGeneration,
) -> ImageRemovalResult {
    if plan.connection_generation != generation {
        return ImageRemovalResult::unavailable(
            plan,
            GatewayError::new(
                GatewayErrorKind::Conflict,
                "Docker reconnected after confirmation; review the image again before removing it.",
            ),
        );
    }
    match gateway.remove_image(&plan.exact_reference).await {
        Ok(records) => ImageRemovalResult {
            plan,
            records,
            error: None,
        },
        Err(error) => ImageRemovalResult::unavailable(plan, error),
    }
}

async fn execute_volume_removal(
    gateway: &dyn DockerGateway,
    plan: VolumeRemovalPlan,
    generation: ConnectionGeneration,
) -> VolumeRemovalResult {
    if plan.connection_generation != generation {
        return VolumeRemovalResult::unavailable(
            plan,
            GatewayError::new(
                GatewayErrorKind::Conflict,
                "Docker reconnected after confirmation; review the volume again before removing it.",
            ),
        );
    }
    match gateway.remove_volume(&plan.volume_name).await {
        Ok(()) => VolumeRemovalResult { plan, error: None },
        Err(error) => VolumeRemovalResult::unavailable(plan, error),
    }
}

fn apply_result<T>(
    category: &mut crate::domain::ResourceCategory<T>,
    result: Result<Vec<T>, GatewayError>,
) {
    match result {
        Ok(values) => category.succeed(values),
        Err(error) => category.fail(error),
    }
}

fn before_snapshot_cursor() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .to_string()
}

fn schedule_invalidation(
    invalidated: &mut BTreeSet<ResourceCategoryKind>,
    debounce: &mut Option<std::pin::Pin<Box<tokio::time::Sleep>>>,
    event: &DockerEvent,
) {
    invalidated.insert(event.invalidated_category());
    if event.category == ResourceCategoryKind::Networks
        && matches!(
            event.action,
            crate::domain::DockerEventAction::Connect
                | crate::domain::DockerEventAction::Disconnect
        )
    {
        invalidated.insert(ResourceCategoryKind::Containers);
    }
    if debounce.is_none() {
        *debounce = Some(Box::pin(tokio::time::sleep(EVENT_DEBOUNCE)));
    }
}

fn reconnect_delay(attempt: u32) -> Duration {
    let exponent = attempt.min(6);
    let base = RECONNECT_BASE_DELAY.saturating_mul(1_u32 << exponent);
    let jitter = Duration::from_millis(u64::from((attempt.wrapping_mul(37)) % 127));
    base.saturating_add(jitter).min(RECONNECT_MAX_DELAY)
}

#[cfg(test)]
mod tests {
    use super::{
        InventoryStore, SyncRunner, Synchronizer, execute_action_request, execute_image_removal,
        execute_volume_removal, reconnect_delay, schedule_invalidation,
    };
    use crate::{
        docker::{
            ConnectedGateway, DockerEventStream, DockerGateway, DockerGatewayFactory,
            EndpointEnvironment, EndpointSettings, SocketProbe,
        },
        domain::{
            ActionKind, ActionOutcome, ActionRequest, BatchOverall, COMPOSE_PROJECT_LABEL,
            ConnectionGeneration, ConnectionInfo, ContainerId, ContainerState, ContainerSummary,
            ContainerTarget, DockerEvent, DockerEventAction, EngineEndpoint, GatewayError,
            GatewayErrorKind, ImageId, ImageRemovalPlan, ImageRemovalRecord, ImageSummary,
            NetworkId, NetworkSummary, ProjectDeletionOverall, ResourceCategoryKind,
            ResourceFreshness, VolumeName, VolumeRemovalPlan, VolumeSummary, build_deletion_plan,
        },
    };
    use async_trait::async_trait;
    use futures_util::{StreamExt, stream};
    use std::{
        collections::{BTreeMap, BTreeSet},
        path::Path,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, AtomicUsize, Ordering},
        },
        time::Duration,
    };
    use tokio_util::sync::CancellationToken;

    #[tokio::test]
    async fn stats_burst_keeps_original_intervals_and_flushes_on_end() {
        use crate::domain::{ContainerObservationEvent, ContainerSelection, ContainerStatsSample};
        let selection = ContainerSelection {
            container_id: ContainerId::new("api").unwrap(),
            generation: 1,
        };
        let (sender, mut receiver) = tokio::sync::mpsc::channel(4);
        let samples = stream::iter((1..=4).map(|i| {
            Ok(ContainerStatsSample {
                read_at: Some(Duration::from_secs(i * 2)),
                network_rx: Some(i * 2048),
                ..Default::default()
            })
        }));
        let end = super::collect_stats(
            Box::pin(samples),
            &selection,
            &sender,
            &CancellationToken::new(),
        )
        .await;
        assert!(matches!(end, Some(ContainerObservationEvent::StatsEnded)));
        for size in [1, 4] {
            let update = receiver.try_recv().unwrap();
            assert_eq!(update.selection, selection);
            let ContainerObservationEvent::Stats(Ok(history)) = update.event else {
                panic!("missing stats")
            };
            assert_eq!(history.points().len(), size);
            if size == 4 {
                assert_eq!(history.points()[3].rx_per_second, Some(1024.0));
            }
        }
        assert!(receiver.try_recv().is_err());
    }

    #[derive(Clone)]
    struct TestGateway {
        container_calls: Arc<AtomicUsize>,
        volume_error: bool,
        events: Arc<Mutex<Option<DockerEventStream>>>,
    }

    #[async_trait]
    impl DockerGateway for TestGateway {
        async fn list_containers(&self) -> Result<Vec<ContainerSummary>, GatewayError> {
            let call = self.container_calls.fetch_add(1, Ordering::AcqRel);
            let mut containers = vec![container("first")];
            if call > 0 {
                containers.push(container("second"));
            }
            Ok(containers)
        }

        async fn list_images(&self) -> Result<Vec<ImageSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn list_volumes(&self) -> Result<Vec<VolumeSummary>, GatewayError> {
            if self.volume_error {
                Err(GatewayError::new(
                    GatewayErrorKind::DaemonUnavailable,
                    "volume inventory unavailable",
                ))
            } else {
                Ok(Vec::new())
            }
        }

        async fn list_networks(&self) -> Result<Vec<NetworkSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn subscribe_events(
            &self,
            _: Option<crate::domain::EventCursor>,
        ) -> Result<DockerEventStream, GatewayError> {
            let mut events = match self.events.lock() {
                Ok(events) => events,
                Err(poisoned) => poisoned.into_inner(),
            };
            Ok(events.take().unwrap_or_else(|| Box::pin(stream::pending())))
        }
    }

    struct TestFactory {
        gateway: TestGateway,
        connection_calls: Arc<AtomicUsize>,
    }

    struct ActionGateway;

    struct ImageActionGateway {
        response: Result<Vec<ImageRemovalRecord>, GatewayError>,
        targets: Arc<Mutex<Vec<String>>>,
    }

    struct VolumeActionGateway {
        response: Result<(), GatewayError>,
        targets: Arc<Mutex<Vec<VolumeName>>>,
    }

    #[derive(Clone)]
    struct DeletionGateway {
        state: Arc<Mutex<DeletionState>>,
    }

    struct DeletionState {
        containers: Vec<ContainerSummary>,
        networks: Vec<NetworkSummary>,
        calls: Vec<String>,
        fail_stop: bool,
        inject_new_member_after_stop: bool,
        fail_network_removal: bool,
    }

    #[async_trait]
    impl DockerGateway for ActionGateway {
        async fn list_containers(&self) -> Result<Vec<ContainerSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn list_images(&self) -> Result<Vec<ImageSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn list_volumes(&self) -> Result<Vec<VolumeSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn list_networks(&self) -> Result<Vec<NetworkSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn start_container(&self, id: &ContainerId) -> Result<(), GatewayError> {
            if id.as_str() == "first" {
                tokio::time::sleep(Duration::from_millis(15)).await;
                Ok(())
            } else {
                Err(GatewayError::new(
                    GatewayErrorKind::Conflict,
                    "simulated failure",
                ))
            }
        }

        async fn subscribe_events(
            &self,
            _: Option<crate::domain::EventCursor>,
        ) -> Result<DockerEventStream, GatewayError> {
            Ok(Box::pin(stream::pending()))
        }
    }

    #[async_trait]
    impl DockerGateway for ImageActionGateway {
        async fn list_containers(&self) -> Result<Vec<ContainerSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn list_images(&self) -> Result<Vec<ImageSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn list_volumes(&self) -> Result<Vec<VolumeSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn list_networks(&self) -> Result<Vec<NetworkSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn remove_image(
            &self,
            exact_reference: &str,
        ) -> Result<Vec<ImageRemovalRecord>, GatewayError> {
            match self.targets.lock() {
                Ok(mut targets) => targets.push(exact_reference.to_owned()),
                Err(poisoned) => poisoned.into_inner().push(exact_reference.to_owned()),
            }
            self.response.clone()
        }

        async fn subscribe_events(
            &self,
            _: Option<crate::domain::EventCursor>,
        ) -> Result<DockerEventStream, GatewayError> {
            Ok(Box::pin(stream::pending()))
        }
    }

    #[async_trait]
    impl DockerGateway for VolumeActionGateway {
        async fn list_containers(&self) -> Result<Vec<ContainerSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn list_images(&self) -> Result<Vec<ImageSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn list_volumes(&self) -> Result<Vec<VolumeSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn list_networks(&self) -> Result<Vec<NetworkSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn remove_volume(&self, volume_name: &VolumeName) -> Result<(), GatewayError> {
            match self.targets.lock() {
                Ok(mut targets) => targets.push(volume_name.clone()),
                Err(poisoned) => poisoned.into_inner().push(volume_name.clone()),
            }
            self.response.clone()
        }

        async fn subscribe_events(
            &self,
            _: Option<crate::domain::EventCursor>,
        ) -> Result<DockerEventStream, GatewayError> {
            Ok(Box::pin(stream::pending()))
        }
    }

    #[async_trait]
    impl DockerGateway for DeletionGateway {
        async fn list_containers(&self) -> Result<Vec<ContainerSummary>, GatewayError> {
            Ok(lock_deletion_state(&self.state).containers.clone())
        }

        async fn list_images(&self) -> Result<Vec<ImageSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn list_volumes(&self) -> Result<Vec<VolumeSummary>, GatewayError> {
            Ok(Vec::new())
        }

        async fn list_networks(&self) -> Result<Vec<NetworkSummary>, GatewayError> {
            Ok(lock_deletion_state(&self.state).networks.clone())
        }

        async fn stop_container(&self, id: &ContainerId) -> Result<(), GatewayError> {
            let mut state = lock_deletion_state(&self.state);
            state.calls.push(format!("stop:{}", id.as_str()));
            if state.fail_stop {
                return Err(GatewayError::new(
                    GatewayErrorKind::Conflict,
                    "simulated stop failure",
                ));
            }
            if let Some(container) = state
                .containers
                .iter_mut()
                .find(|container| &container.id == id)
            {
                container.state = ContainerState::Exited;
            }
            if state.inject_new_member_after_stop {
                state.inject_new_member_after_stop = false;
                state
                    .containers
                    .push(compose_container("new-member", ContainerState::Running));
            }
            Ok(())
        }

        async fn remove_container(&self, id: &ContainerId) -> Result<(), GatewayError> {
            let mut state = lock_deletion_state(&self.state);
            state
                .calls
                .push(format!("remove-container:{}", id.as_str()));
            state.containers.retain(|container| &container.id != id);
            Ok(())
        }

        async fn inspect_network(&self, id: &NetworkId) -> Result<NetworkSummary, GatewayError> {
            let mut state = lock_deletion_state(&self.state);
            state.calls.push(format!("inspect-network:{}", id.as_str()));
            state
                .networks
                .iter()
                .find(|network| &network.id == id)
                .cloned()
                .ok_or_else(|| GatewayError::new(GatewayErrorKind::NotFound, "network absent"))
        }

        async fn remove_network(&self, id: &NetworkId) -> Result<(), GatewayError> {
            let mut state = lock_deletion_state(&self.state);
            state.calls.push(format!("remove-network:{}", id.as_str()));
            if state.fail_network_removal {
                return Err(GatewayError::new(
                    GatewayErrorKind::Conflict,
                    "simulated network conflict",
                ));
            }
            state.networks.retain(|network| &network.id != id);
            Ok(())
        }

        async fn subscribe_events(
            &self,
            _: Option<crate::domain::EventCursor>,
        ) -> Result<DockerEventStream, GatewayError> {
            Ok(Box::pin(stream::pending()))
        }
    }

    #[async_trait]
    impl DockerGatewayFactory for TestFactory {
        async fn connect(&self, _: &EngineEndpoint) -> Result<ConnectedGateway, GatewayError> {
            self.connection_calls.fetch_add(1, Ordering::AcqRel);
            Ok(ConnectedGateway {
                info: ConnectionInfo {
                    endpoint_display: "/test.sock".to_owned(),
                    engine_version: "test".to_owned(),
                    api_version: "test".to_owned(),
                    operating_system: Some("linux".to_owned()),
                    architecture: None,
                    rootless_hint: None,
                },
                gateway: Arc::new(self.gateway.clone()),
            })
        }
    }

    struct NeverProbe;

    impl SocketProbe for NeverProbe {
        fn exists(&self, _: &Path) -> bool {
            false
        }
    }

    fn container(id: &str) -> ContainerSummary {
        ContainerSummary {
            id: ContainerId::new(id).expect("test ID"),
            names: vec![format!("/{id}")],
            image_reference: None,
            image_id: None,
            created_at: None,
            state: ContainerState::Running,
            status: None,
            health: None,
            ports: Vec::new(),
            mounts: Vec::new(),
            networks: Vec::new(),
            labels: BTreeMap::new(),
        }
    }

    pub(super) fn compose_container(id: &str, state: ContainerState) -> ContainerSummary {
        let mut container = container(id);
        container.state = state;
        container
            .labels
            .insert(COMPOSE_PROJECT_LABEL.to_owned(), "demo".to_owned());
        container
    }

    fn compose_network(id: &str) -> NetworkSummary {
        let mut labels = BTreeMap::new();
        labels.insert(COMPOSE_PROJECT_LABEL.to_owned(), "demo".to_owned());
        NetworkSummary {
            id: NetworkId::new(id).expect("test ID"),
            name: id.to_owned(),
            driver: None,
            scope: None,
            internal: Some(false),
            attachable: Some(false),
            ingress: Some(false),
            labels,
            ranges: vec![],
            endpoints: None,
        }
    }

    fn lock_deletion_state(
        state: &Arc<Mutex<DeletionState>>,
    ) -> std::sync::MutexGuard<'_, DeletionState> {
        match state.lock() {
            Ok(state) => state,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn deletion_runner(store: InventoryStore) -> SyncRunner {
        let gateway = TestGateway {
            container_calls: Arc::new(AtomicUsize::new(0)),
            volume_error: false,
            events: Arc::new(Mutex::new(None)),
        };
        let (sender, receiver) = tokio::sync::mpsc::channel(1);
        drop(sender);
        SyncRunner {
            sampling_session: tokio::sync::watch::channel(None).0,
            synchronizer: Arc::new(test_synchronizer(store, gateway)),
            prepared: None,
            receiver,
            cancellation: CancellationToken::new(),
            manual_refresh_pending: Arc::new(AtomicBool::new(false)),
        }
    }

    fn deletion_plan(
        state: &Arc<Mutex<DeletionState>>,
    ) -> crate::domain::ComposeProjectDeletionPlan {
        let state = lock_deletion_state(state);
        build_deletion_plan(
            crate::domain::ComposeProjectName::new("demo").expect("project"),
            ConnectionGeneration::default(),
            std::time::SystemTime::now(),
            &state.containers,
            ResourceFreshness::Fresh,
            &state.networks,
            ResourceFreshness::Fresh,
        )
        .expect("fresh plan")
    }

    fn test_synchronizer(store: InventoryStore, gateway: TestGateway) -> Synchronizer {
        Synchronizer::new(
            store,
            Arc::new(TestFactory {
                gateway,
                connection_calls: Arc::new(AtomicUsize::new(0)),
            }),
            EndpointEnvironment::from_pairs([(
                "DOCKER_HOST".to_owned(),
                "unix:///test.sock".to_owned(),
            )]),
            Arc::new(NeverProbe),
        )
    }

    async fn wait_until(store: &InventoryStore, predicate: impl Fn(&super::InventoryView) -> bool) {
        let mut updates = store.subscribe();
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if predicate(&store.current()) {
                    return;
                }
                updates.changed().await.expect("synchronizer remains alive");
            }
        })
        .await
        .expect("expected inventory update");
    }

    #[tokio::test]
    async fn disk_usage_coalesces_navigation_and_only_retries_explicitly() {
        let store = InventoryStore::default();
        let gateway: Arc<dyn DockerGateway> = Arc::new(TestGateway {
            container_calls: Arc::default(),
            volume_error: false,
            events: Arc::default(),
        });
        let mut usage = super::UsageRead::default();
        assert!(usage.pending.is_empty());
        for explicit in [false, true, false] {
            usage.start(&store, &gateway, explicit);
        }
        assert_eq!(usage.pending.len(), 1);
        assert!(matches!(
            usage.changed().await,
            super::UsageState::Unavailable
        ));
        usage.start(&store, &gateway, false);
        assert!(usage.pending.is_empty());
        usage.start(&store, &gateway, true);
        assert_eq!(usage.pending.len(), 1);
    }

    #[test]
    fn reconnect_delay_is_bounded() {
        assert!(reconnect_delay(100) <= std::time::Duration::from_secs(30));
    }

    #[tokio::test]
    async fn event_bursts_coalesce_by_category() {
        let mut invalidated = BTreeSet::default();
        let mut debounce = None;
        let event = DockerEvent {
            category: ResourceCategoryKind::Containers,
            action: DockerEventAction::Create,
            actor_id: "id".to_owned(),
            attributes: BTreeMap::new(),
            timestamp_seconds: 0,
            timestamp_nanos: None,
        };
        schedule_invalidation(&mut invalidated, &mut debounce, &event);
        schedule_invalidation(&mut invalidated, &mut debounce, &event);

        assert_eq!(invalidated.len(), 1);
        assert!(debounce.is_some());
    }

    #[tokio::test]
    async fn partial_category_failure_keeps_other_categories_fresh() {
        let store = InventoryStore::default();
        let gateway = TestGateway {
            container_calls: Arc::new(AtomicUsize::new(0)),
            volume_error: true,
            events: Arc::new(Mutex::new(Some(Box::pin(stream::pending())))),
        };
        let handle = test_synchronizer(store.clone(), gateway).start(EndpointSettings::default());

        wait_until(&store, |view| {
            view.snapshot.containers.freshness == ResourceFreshness::Fresh
                && view.snapshot.volumes.freshness == ResourceFreshness::Unavailable
        })
        .await;
        let view = store.current();
        assert_eq!(view.snapshot.containers.values.len(), 1);
        assert!(view.snapshot.volumes.values.is_empty());
        handle.shutdown().await;
    }

    #[tokio::test]
    async fn ssh_switch_rejects_old_actions_even_with_identical_container_ids() {
        let calls = Arc::new(AtomicUsize::new(0));
        let store = InventoryStore::default();
        let handle = test_synchronizer(
            store.clone(),
            TestGateway {
                container_calls: calls.clone(),
                volume_error: false,
                events: Arc::new(Mutex::new(None)),
            },
        )
        .start(EndpointSettings::default());
        wait_until(&store, |view| {
            view.snapshot.containers.freshness == ResourceFreshness::Fresh
        })
        .await;
        let old = store.current();
        let profile = crate::domain::SshProfile {
            user: "operator".into(),
            host: "test.invalid".into(),
            ..Default::default()
        };
        let prefs = crate::docker::Preferences {
            selected_ssh: Some(0),
            profiles: vec![profile],
            ..Default::default()
        };
        handle.test_endpoint(&prefs.endpoint()).await.unwrap();
        assert!(!store.current().remote());
        let next = handle.apply_endpoint(prefs, None).await.unwrap();
        wait_until(&store, |view| {
            view.remote() && view.snapshot.containers.freshness == ResourceFreshness::Fresh
        })
        .await;
        assert!(next > old.snapshot.generation);
        let target = &old.snapshot.containers.values[0];
        assert_eq!(*target, store.current().snapshot.containers.values[0]);
        let result = handle
            .for_generation(old.snapshot.generation)
            .perform(ActionRequest::new(
                ActionKind::Stop,
                vec![ContainerTarget {
                    container_id: target.id.clone(),
                    display_name: target.names[0].clone(),
                }],
            ))
            .await;
        assert_eq!(result.targets[0].outcome, ActionOutcome::Failed);
        // Dispatch would have refreshed the remote inventory a third time.
        assert_eq!(calls.load(Ordering::Acquire), 2);
        handle.shutdown().await;
    }

    #[tokio::test]
    async fn preference_probe_commit_reset_and_old_handle_isolation() {
        use crate::docker::Preferences;
        let calls = Arc::new(AtomicUsize::new(0));
        let store = InventoryStore::default();
        let gateway = TestGateway {
            container_calls: calls.clone(),
            volume_error: false,
            events: Arc::new(Mutex::new(None)),
        };
        let handle = test_synchronizer(store.clone(), gateway)
            .start_with_preferences(EndpointSettings::default(), false);
        wait_until(&store, |v| {
            matches!(
                v.connection,
                crate::domain::ConnectionState::Disconnected(_)
            )
        })
        .await;
        handle.refresh().await;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.json");
        let prefs = Preferences {
            socket: Some("/chosen.sock".into()),
            auto_connect: false,
            ..Preferences::default()
        };
        handle.test_endpoint(&prefs.endpoint()).await.unwrap();
        assert_eq!(calls.load(Ordering::Acquire), 0);
        let generation = handle
            .apply_endpoint(prefs.clone(), Some(path.clone()))
            .await
            .unwrap();
        wait_until(&store, |v| {
            v.snapshot.containers.freshness == ResourceFreshness::Fresh
        })
        .await;
        assert_eq!(calls.load(Ordering::Acquire), 1);
        let old = handle.for_generation(generation);
        for bad in ["ssh://example", "relative"] {
            let invalid = Preferences {
                socket: Some(bad.into()),
                ..prefs.clone()
            };
            assert!(handle.test_endpoint(&invalid.endpoint()).await.is_err());
            assert!(
                handle
                    .apply_endpoint(invalid, Some(path.clone()))
                    .await
                    .is_err()
            );
        }
        let reset = Preferences {
            socket: None,
            ..prefs.clone()
        };
        assert!(
            handle
                .apply_endpoint(reset.clone(), Some(root.path().to_owned()))
                .await
                .is_err()
        );
        assert_eq!(store.current().snapshot.generation, generation);
        assert_eq!(Preferences::load(&path).unwrap(), prefs);
        let next = handle
            .apply_endpoint(reset.clone(), Some(path.clone()))
            .await
            .unwrap();
        wait_until(&store, |v| {
            v.snapshot.containers.freshness == ResourceFreshness::Fresh
        })
        .await;
        assert!(next > generation);
        assert_eq!(
            store.current().endpoint,
            Some(EngineEndpoint::unix_socket("/test.sock"))
        );
        assert_eq!(Preferences::load(&path).unwrap(), reset);
        assert!(
            old.prepare_volume_removal(VolumeName::new("cached").unwrap())
                .await
                .is_err()
        );
        assert_eq!(calls.load(Ordering::Acquire), 2);
        handle.shutdown().await;
    }

    #[tokio::test]
    async fn event_burst_refreshes_once_and_switching_endpoints_clears_history() {
        let event = DockerEvent {
            category: ResourceCategoryKind::Containers,
            action: DockerEventAction::Create,
            actor_id: "second".to_owned(),
            attributes: BTreeMap::new(),
            timestamp_seconds: 1,
            timestamp_nanos: None,
        };
        let replay = event.clone();
        let events = stream::iter((0..150).map(move |i| {
            Ok(DockerEvent {
                actor_id: format!("actor-{i}"),
                ..replay.clone()
            })
        }))
        .chain(stream::pending());
        let calls = Arc::new(AtomicUsize::new(0));
        let store = InventoryStore::default();
        let gateway = TestGateway {
            container_calls: calls.clone(),
            volume_error: false,
            events: Arc::new(Mutex::new(Some(Box::pin(events)))),
        };
        let handle = test_synchronizer(store.clone(), gateway).start(EndpointSettings::default());

        wait_until(&store, |view| {
            view.snapshot.containers.freshness == ResourceFreshness::Fresh
                && view.snapshot.containers.values.len() == 2
        })
        .await;
        let before = store.current();
        assert_eq!(calls.load(Ordering::Acquire), 2);
        assert_eq!(before.recent_events.latest().len(), 4);
        assert_eq!(
            before.recent_events.latest().next().unwrap().identity,
            "actor-149"
        );

        handle
            .set_endpoint(EndpointSettings {
                configured_unix_socket: Some("/other.sock".into()),
                ..EndpointSettings::default()
            })
            .await;
        wait_until(&store, |view| {
            view.endpoint == Some(EngineEndpoint::unix_socket("/other.sock"))
                && view.snapshot.containers.freshness == ResourceFreshness::Fresh
        })
        .await;
        store.record_event(before.snapshot.generation, &event);
        assert_eq!(store.current().recent_events.latest().len(), 0);
        handle.shutdown().await;
    }

    #[tokio::test]
    async fn interrupted_event_stream_reconnects_and_refreshes_a_new_generation() {
        let events = stream::once(async {
            Err(GatewayError::new(
                GatewayErrorKind::StreamInterrupted,
                "test stream interruption",
            ))
        })
        .chain(stream::pending());
        let store = InventoryStore::default();
        let connection_calls = Arc::new(AtomicUsize::new(0));
        let gateway = TestGateway {
            container_calls: Arc::new(AtomicUsize::new(0)),
            volume_error: false,
            events: Arc::new(Mutex::new(Some(Box::pin(events)))),
        };
        let synchronizer = Synchronizer::new(
            store.clone(),
            Arc::new(TestFactory {
                gateway,
                connection_calls: connection_calls.clone(),
            }),
            EndpointEnvironment::from_pairs([(
                "DOCKER_HOST".to_owned(),
                "unix:///test.sock".to_owned(),
            )]),
            Arc::new(NeverProbe),
        );
        let handle = synchronizer.start(EndpointSettings::default());

        wait_until(&store, |view| {
            connection_calls.load(Ordering::Acquire) >= 2
                && view.snapshot.generation.0 >= 2
                && view.snapshot.containers.freshness == ResourceFreshness::Fresh
        })
        .await;
        handle.shutdown().await;
    }

    #[tokio::test]
    async fn batch_actions_keep_input_order_and_report_partial_failure() {
        let request = ActionRequest::new(
            ActionKind::Start,
            vec![
                ContainerTarget {
                    container_id: ContainerId::new("first").expect("test ID"),
                    display_name: "first".to_owned(),
                },
                ContainerTarget {
                    container_id: ContainerId::new("second").expect("test ID"),
                    display_name: "second".to_owned(),
                },
            ],
        );
        let result =
            execute_action_request(&ActionGateway, request, &CancellationToken::new()).await;

        assert_eq!(result.overall, BatchOverall::CompletedWithErrors);
        assert_eq!(result.targets[0].display_name, "first");
        assert_eq!(result.targets[0].outcome, ActionOutcome::Succeeded);
        assert_eq!(result.targets[1].display_name, "second");
        assert_eq!(result.targets[1].outcome, ActionOutcome::Failed);
    }

    #[tokio::test]
    async fn image_removal_uses_the_confirmed_target_and_keeps_every_record() {
        let targets = Arc::new(Mutex::new(Vec::new()));
        let gateway = ImageActionGateway {
            response: Ok(vec![
                ImageRemovalRecord::Untagged("demo:latest".to_owned()),
                ImageRemovalRecord::Deleted("sha256:abc".to_owned()),
            ]),
            targets: targets.clone(),
        };
        let plan = ImageRemovalPlan {
            connection_generation: ConnectionGeneration::default(),
            captured_at: std::time::SystemTime::now(),
            image_id: ImageId::new("sha256:abc").expect("ID"),
            exact_reference: "demo:latest".to_owned(),
            known_references: Vec::new(),
        };

        let result = execute_image_removal(&gateway, plan, ConnectionGeneration::default()).await;

        assert!(result.error.is_none());
        assert_eq!(result.records.len(), 2);
        assert_eq!(
            *targets.lock().expect("target calls"),
            ["demo:latest".to_owned()]
        );
    }

    #[tokio::test]
    async fn image_conflict_is_reported_without_false_success() {
        let gateway = ImageActionGateway {
            response: Err(GatewayError::new(
                GatewayErrorKind::Conflict,
                "Docker blocked image removal: image is being used by stopped container worker.",
            )),
            targets: Arc::new(Mutex::new(Vec::new())),
        };
        let plan = ImageRemovalPlan {
            connection_generation: ConnectionGeneration::default(),
            captured_at: std::time::SystemTime::now(),
            image_id: ImageId::new("sha256:abc").expect("ID"),
            exact_reference: "sha256:abc".to_owned(),
            known_references: Vec::new(),
        };

        let result = execute_image_removal(&gateway, plan, ConnectionGeneration::default()).await;

        assert!(result.records.is_empty());
        assert_eq!(
            result.error.as_ref().map(|error| error.kind),
            Some(GatewayErrorKind::Conflict)
        );
    }

    #[tokio::test]
    async fn volume_removal_uses_the_exact_confirmed_name() {
        let targets = Arc::new(Mutex::new(Vec::new()));
        let gateway = VolumeActionGateway {
            response: Ok(()),
            targets: targets.clone(),
        };
        let plan = VolumeRemovalPlan {
            connection_generation: ConnectionGeneration::default(),
            captured_at: std::time::SystemTime::now(),
            volume_name: VolumeName::new("database_data").expect("name"),
            known_attachments: Vec::new(),
        };

        let result = execute_volume_removal(&gateway, plan, ConnectionGeneration::default()).await;

        assert!(result.error.is_none());
        assert_eq!(
            *targets.lock().expect("target calls"),
            [VolumeName::new("database_data").expect("name")]
        );
    }

    #[tokio::test]
    async fn volume_conflict_is_reported_without_false_success() {
        let gateway = VolumeActionGateway {
            response: Err(GatewayError::new(
                GatewayErrorKind::Conflict,
                "Docker blocked volume removal: volume is in use.",
            )),
            targets: Arc::new(Mutex::new(Vec::new())),
        };
        let plan = VolumeRemovalPlan {
            connection_generation: ConnectionGeneration::default(),
            captured_at: std::time::SystemTime::now(),
            volume_name: VolumeName::new("database_data").expect("name"),
            known_attachments: Vec::new(),
        };

        let result = execute_volume_removal(&gateway, plan, ConnectionGeneration::default()).await;

        assert_eq!(
            result.error.as_ref().map(|error| error.kind),
            Some(GatewayErrorKind::Conflict)
        );
    }

    #[tokio::test]
    async fn project_deletion_stops_removes_then_cleans_only_confirmed_networks() {
        let state = Arc::new(Mutex::new(DeletionState {
            containers: vec![
                compose_container("member", ContainerState::Running),
                container("unrelated"),
            ],
            networks: vec![
                compose_network("project-network"),
                NetworkSummary {
                    id: NetworkId::new("external-network").expect("test ID"),
                    name: "external-network".to_owned(),
                    driver: None,
                    scope: None,
                    internal: Some(false),
                    attachable: Some(false),
                    ingress: Some(false),
                    labels: BTreeMap::new(),
                    ranges: vec![],
                    endpoints: Some(
                        [(
                            "member".to_owned(),
                            crate::domain::NetworkEndpoint::default(),
                        )]
                        .into(),
                    ),
                },
            ],
            calls: Vec::new(),
            fail_stop: false,
            inject_new_member_after_stop: false,
            fail_network_removal: false,
        }));
        let gateway = DeletionGateway {
            state: state.clone(),
        };
        let runner = deletion_runner(InventoryStore::default());

        let result = runner
            .execute_project_deletion(
                ConnectionGeneration::default(),
                &gateway,
                deletion_plan(&state),
            )
            .await;

        assert_eq!(result.overall, ProjectDeletionOverall::Succeeded);
        let state = lock_deletion_state(&state);
        assert_eq!(
            state.calls,
            vec![
                "stop:member",
                "remove-container:member",
                "inspect-network:project-network",
                "remove-network:project-network",
            ]
        );
        assert_eq!(state.containers.len(), 1);
        assert_eq!(state.containers[0].id.as_str(), "unrelated");
        assert_eq!(state.networks.len(), 1);
        assert_eq!(state.networks[0].id.as_str(), "external-network");
    }

    #[tokio::test]
    async fn project_deletion_stop_failure_is_a_hard_removal_barrier() {
        let state = Arc::new(Mutex::new(DeletionState {
            containers: vec![compose_container("member", ContainerState::Running)],
            networks: vec![compose_network("project-network")],
            calls: Vec::new(),
            fail_stop: true,
            inject_new_member_after_stop: false,
            fail_network_removal: false,
        }));
        let gateway = DeletionGateway {
            state: state.clone(),
        };
        let runner = deletion_runner(InventoryStore::default());

        let result = runner
            .execute_project_deletion(
                ConnectionGeneration::default(),
                &gateway,
                deletion_plan(&state),
            )
            .await;

        assert_eq!(result.overall, ProjectDeletionOverall::CompletedWithErrors);
        let state = lock_deletion_state(&state);
        assert_eq!(state.calls, vec!["stop:member"]);
        assert_eq!(state.containers.len(), 1);
        assert_eq!(state.networks.len(), 1);
    }

    #[tokio::test]
    async fn new_unconfirmed_member_aborts_before_container_removal() {
        let state = Arc::new(Mutex::new(DeletionState {
            containers: vec![compose_container("member", ContainerState::Running)],
            networks: vec![compose_network("project-network")],
            calls: Vec::new(),
            fail_stop: false,
            inject_new_member_after_stop: true,
            fail_network_removal: false,
        }));
        let gateway = DeletionGateway {
            state: state.clone(),
        };
        let runner = deletion_runner(InventoryStore::default());

        let result = runner
            .execute_project_deletion(
                ConnectionGeneration::default(),
                &gateway,
                deletion_plan(&state),
            )
            .await;

        assert_eq!(
            result.overall,
            ProjectDeletionOverall::ReconciliationRequired
        );
        assert_eq!(lock_deletion_state(&state).calls, vec!["stop:member"]);
    }

    #[tokio::test]
    async fn failed_confirmed_network_is_retained_as_an_exact_retry_target() {
        let state = Arc::new(Mutex::new(DeletionState {
            containers: vec![compose_container("member", ContainerState::Exited)],
            networks: vec![compose_network("project-network")],
            calls: Vec::new(),
            fail_stop: false,
            inject_new_member_after_stop: false,
            fail_network_removal: true,
        }));
        let gateway = DeletionGateway {
            state: state.clone(),
        };
        let runner = deletion_runner(InventoryStore::default());

        let result = runner
            .execute_project_deletion(
                ConnectionGeneration::default(),
                &gateway,
                deletion_plan(&state),
            )
            .await;

        assert_eq!(result.overall, ProjectDeletionOverall::CompletedWithErrors);
        assert_eq!(result.remaining_retry_targets.len(), 1);
        assert_eq!(
            result.remaining_retry_targets[0].network_id.as_str(),
            "project-network"
        );
        lock_deletion_state(&state).fail_network_removal = false;
        let retry = runner
            .retry_project_networks(
                ConnectionGeneration::default(),
                &gateway,
                result.plan,
                result.remaining_retry_targets,
            )
            .await;
        assert_eq!(retry.overall, ProjectDeletionOverall::Succeeded);
        assert!(lock_deletion_state(&state).networks.is_empty());
    }
}
