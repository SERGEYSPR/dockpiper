use crate::{
    docker::{
        DockerGateway, DockerGatewayFactory, EndpointEnvironment, EndpointSettings, SocketProbe,
        resolve_endpoint,
    },
    domain::{
        ActionKind, ActionOutcome, ActionRequest, BatchActionResult, BatchOverall,
        ComposeProjectDeletionPlan, ComposeProjectName, ConfirmedNetworkTarget,
        ConnectionGeneration, ConnectionState, DeletionOutcome, DeletionPhase,
        DeletionResourceKind, DeletionTargetResult, DockerEvent, EventCursor, GatewayError,
        GatewayErrorKind, InventorySnapshot, ProjectDeletionOverall, ProjectDeletionResult,
        ResourceCategoryKind, TargetActionResult, belongs_to_project, build_deletion_plan,
        container_requires_stop, project_member_ids,
    },
};
use futures_util::{StreamExt, stream};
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
const RECONNECT_BASE_DELAY: Duration = Duration::from_millis(500);
const RECONNECT_MAX_DELAY: Duration = Duration::from_secs(30);

#[derive(Clone, Debug)]
pub struct InventoryView {
    pub connection: ConnectionState,
    pub snapshot: InventorySnapshot,
}

impl InventoryView {
    fn initial() -> Self {
        Self {
            connection: ConnectionState::Connecting,
            snapshot: InventorySnapshot::loading(ConnectionGeneration::default()),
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

    fn begin_generation(&self, generation: ConnectionGeneration) {
        self.update(|view| {
            view.connection = ConnectionState::Connecting;
            view.snapshot = InventorySnapshot::loading(generation);
        });
    }

    fn set_connected(&self, generation: ConnectionGeneration, info: crate::domain::ConnectionInfo) {
        self.update(|view| {
            if view.snapshot.generation == generation {
                view.connection = ConnectionState::Connected(info);
            }
        });
    }

    fn set_disconnected(&self, error: GatewayError) {
        self.update(|view| view.connection = ConnectionState::Disconnected(error));
    }

    fn set_reconnecting(&self, error: GatewayError, attempt: u32) {
        self.update(|view| {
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

enum SyncCommand {
    ManualRefresh,
    Lifecycle(ActionRequest, oneshot::Sender<BatchActionResult>),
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
    SetEndpoint(EndpointSettings),
    Shutdown,
}

#[derive(Clone)]
pub struct SyncHandle {
    commands: mpsc::Sender<SyncCommand>,
    manual_refresh_pending: Arc<AtomicBool>,
    cancellation: CancellationToken,
}

impl SyncHandle {
    pub fn cancel(&self) {
        self.cancellation.cancel();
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

    pub async fn set_endpoint(&self, settings: EndpointSettings) {
        let _ = self.commands.send(SyncCommand::SetEndpoint(settings)).await;
    }

    pub async fn perform(&self, request: ActionRequest) -> BatchActionResult {
        let unavailable = GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Docker is not connected for this action.",
        );
        let fallback = BatchActionResult::unavailable(&request, &unavailable);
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

    pub async fn shutdown(&self) {
        self.cancel();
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
        let (commands, receiver) = mpsc::channel(16);
        let cancellation = CancellationToken::new();
        let handle = SyncHandle {
            commands,
            manual_refresh_pending: Arc::new(AtomicBool::new(false)),
            cancellation: cancellation.clone(),
        };
        let runner = SyncRunner {
            synchronizer: self,
            receiver,
            cancellation,
            manual_refresh_pending: handle.manual_refresh_pending.clone(),
        };
        tokio::spawn(runner.run(initial_settings));
        handle
    }
}

struct SyncRunner {
    synchronizer: Synchronizer,
    receiver: mpsc::Receiver<SyncCommand>,
    cancellation: CancellationToken,
    manual_refresh_pending: Arc<AtomicBool>,
}

impl SyncRunner {
    async fn run(mut self, mut settings: EndpointSettings) {
        let mut generation = ConnectionGeneration::default();
        let mut reconnect_attempt = 0_u32;

        loop {
            if self.cancellation.is_cancelled() {
                return;
            }

            generation = generation.next();
            let endpoint = match resolve_endpoint(
                &settings,
                &self.synchronizer.environment,
                self.synchronizer.probe.as_ref(),
            ) {
                Ok(endpoint) => endpoint,
                Err(error) => {
                    self.synchronizer.store.set_disconnected(error.clone());
                    match self.wait_for_retry(&mut settings, reconnect_attempt).await {
                        RetryDecision::Retry => {
                            reconnect_attempt = reconnect_attempt.saturating_add(1);
                            continue;
                        }
                        RetryDecision::Shutdown => return,
                    }
                }
            };

            self.synchronizer.store.begin_generation(generation);
            let connected = match self.synchronizer.factory.connect(&endpoint).await {
                Ok(connected) => connected,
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
            command = self.receiver.recv() => self.command_to_retry(command, settings),
            () = tokio::time::sleep(delay) => RetryDecision::Retry,
        }
    }

    fn command_to_retry(
        &self,
        command: Option<SyncCommand>,
        settings: &mut EndpointSettings,
    ) -> RetryDecision {
        match command {
            Some(SyncCommand::SetEndpoint(new_settings)) => {
                *settings = new_settings;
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
            Some(SyncCommand::Shutdown) | None => RetryDecision::Shutdown,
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

        loop {
            tokio::select! {
                () = self.cancellation.cancelled() => return SessionDecision::Shutdown,
                command = self.receiver.recv() => match command {
                    Some(SyncCommand::ManualRefresh) => {
                        self.manual_refresh_pending.store(false, Ordering::Release);
                        self.refresh_all(generation, gateway.as_ref()).await;
                    }
                    Some(SyncCommand::Lifecycle(request, response)) => {
                        let result = execute_action_request(
                            gateway.as_ref(),
                            request,
                            &self.cancellation,
                        ).await;
                        self.refresh_category(generation, gateway.as_ref(), ResourceCategoryKind::Containers).await;
                        let _ = response.send(result);
                    }
                    Some(SyncCommand::PrepareProjectDeletion(project, response)) => {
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
                    Some(SyncCommand::DeleteProject(plan, response)) => {
                        let result = self.execute_project_deletion(generation, gateway.as_ref(), plan).await;
                        let _ = response.send(result);
                    }
                    Some(SyncCommand::RetryProjectNetworks(plan, targets, response)) => {
                        let result = self.retry_project_networks(generation, gateway.as_ref(), plan, targets).await;
                        let _ = response.send(result);
                    }
                    Some(SyncCommand::SetEndpoint(new_settings)) => {
                        *settings = new_settings;
                        return SessionDecision::ChangedEndpoint;
                    }
                    Some(SyncCommand::Shutdown) | None => return SessionDecision::Shutdown,
                },
                event = stream.next() => match event {
                    Some(Ok(event)) => schedule_invalidation(&mut invalidated, &mut debounce, &event),
                    Some(Err(error)) => return SessionDecision::Reconnect(error),
                    None => return SessionDecision::Reconnect(GatewayError::new(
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
        }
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
        InventoryStore, SyncRunner, Synchronizer, execute_action_request, reconnect_delay,
        schedule_invalidation,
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
            GatewayErrorKind, ImageSummary, NetworkId, NetworkSummary, ProjectDeletionOverall,
            ResourceCategoryKind, ResourceFreshness, VolumeSummary, build_deletion_plan,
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

    fn compose_container(id: &str, state: ContainerState) -> ContainerSummary {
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
            internal: false,
            attachable: false,
            ingress: false,
            labels,
            attached_endpoint_ids: Vec::new(),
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
            synchronizer: test_synchronizer(store, gateway),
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
    async fn an_event_refreshes_its_category_after_the_debounce() {
        let event = DockerEvent {
            category: ResourceCategoryKind::Containers,
            action: DockerEventAction::Create,
            actor_id: "second".to_owned(),
            attributes: BTreeMap::new(),
            timestamp_seconds: 1,
        };
        let events = stream::once(async move { Ok(event) }).chain(stream::pending());
        let store = InventoryStore::default();
        let gateway = TestGateway {
            container_calls: Arc::new(AtomicUsize::new(0)),
            volume_error: false,
            events: Arc::new(Mutex::new(Some(Box::pin(events)))),
        };
        let handle = test_synchronizer(store.clone(), gateway).start(EndpointSettings::default());

        wait_until(&store, |view| {
            view.snapshot.containers.freshness == ResourceFreshness::Fresh
                && view.snapshot.containers.values.len() == 2
        })
        .await;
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
                    internal: false,
                    attachable: false,
                    ingress: false,
                    labels: BTreeMap::new(),
                    attached_endpoint_ids: vec!["member".to_owned()],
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
