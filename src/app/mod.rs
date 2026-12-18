mod build_form;
mod build_view;
mod bulk;
mod compose_file;
mod container_files;
mod feedback;
mod image_view;
mod inspection_view;
mod log_console;
mod log_export;
mod network_view;
mod overview_usage;
mod overview_view;
mod project_log_tab;
mod project_view;
mod registry_view;
mod resource_view;
mod row_actions;
mod run_view;
mod search;
mod settings_view;
mod shell;
mod stats_view;
mod style;
mod terminal;
mod volume_files;
mod volume_view;
mod workload_view;

use self::feedback::{Feedback, Notice, Target};
use self::shell::AppWidgets;
use self::workload_view::WorkloadSelection;
use crate::{
    docker::{BollardGatewayFactory, EndpointEnvironment, SystemSocketProbe},
    domain::{
        ActionKind, ActionRequest, BatchActionResult, BoundedLogBuffer, ComposeProjectDeletionPlan,
        ComposeProjectName, ConnectionGeneration, ConnectionState, ContainerDetails, ContainerId,
        ContainerObservation, ContainerObservationEvent, ContainerSelection, ContainerTarget,
        ImageDetails, ImageId, ImageRemovalPlan, ImageRemovalResult, NetworkId, NetworkSummary,
        ProjectDeletionResult, ResourceCategoryKind, ResourceLink, StatsHistory, VolumeDetails,
        VolumeName, VolumeRemovalPlan, VolumeRemovalResult, WorkloadMode, WorkloadStatus,
        WorkloadTree, actions_available, classify_workloads, project_images, project_resources,
        project_volumes,
    },
    sync::{InventoryStore, InventoryView, SyncHandle, Synchronizer},
};
use relm4::adw::prelude::*;
use relm4::{adw, prelude::*};
use std::{collections::BTreeSet, sync::Arc};

fn install_logging() {
    tracing_subscriber::fmt()
        // Bollard logs serialized Engine bodies at debug and trace, including environment values.
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("bollard::read=warn".parse().expect("static log directive"))
                .add_directive("vt100=off".parse().expect("static log directive"))
                .add_directive(
                    "bollard::docker=warn"
                        .parse()
                        .expect("static log directive"),
                ),
        )
        .with_target(false)
        .init();
}

pub fn run() {
    install_logging();
    let app = RelmApp::new("io.github.native_docker_desktop");
    relm4::main_application().connect_startup(|_| style::install());
    app.run::<App>(());
}

struct App {
    view: InventoryView,
    settings: settings_view::Settings,
    sync: SyncHandle,
    runtime: Arc<tokio::runtime::Runtime>,
    destination: Destination,
    origin: MainPage,
    project_origin: Option<ComposeProjectName>,
    containers: ListState<ContainerId>,
    images: ListState<ImageId>,
    registry: registry_view::Registry,
    build_history: crate::domain::builds::History,
    build_job: Option<(
        crate::domain::builds::Attempt,
        tokio_util::sync::CancellationToken,
    )>,
    build_notice: String,
    builds: ListState<crate::domain::builds::Attempt>,
    run: run_view::State,
    image_usage: image_view::Usage,
    volumes: ListState<VolumeName>,
    networks: ListState<NetworkId>,
    workload_mode: WorkloadMode,
    workload_status: WorkloadStatus,
    expanded_projects: BTreeSet<ComposeProjectName>,
    in_flight: BTreeSet<ContainerId>,
    workloads: WorkloadTree,
    batch: bulk::Batch,
    pending_removal: Option<ContainerTarget>,
    pending_project_deletion: Option<ComposeProjectDeletionPlan>,
    project_preparing: BTreeSet<ComposeProjectName>,
    project_deleting: BTreeSet<ComposeProjectName>,
    feedback: Feedback,
    next_selection_generation: u64,
    observation:
        tokio::sync::watch::Sender<Option<(ConnectionGeneration, ContainerSelection, bool, bool)>>,
    image_in_flight: Option<ImageId>,
    pending_image_removal: Option<ImageRemovalPlan>,
    network_linking: bool,
    network_creating: bool,
    created_network: Option<(Option<NetworkId>, NetworkId)>,
    volume_in_flight: Option<VolumeName>,
    created_volume: Option<(ReadGeneration, crate::domain::VolumeSummary)>,
    pending_volume_removal: Option<VolumeRemovalPlan>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MainPage {
    Overview,
    Containers,
    Images,
    Volumes,
    Networks,
    Builds,
    Settings,
}

impl MainPage {
    fn is_split(self) -> bool {
        matches!(self, Self::Volumes | Self::Networks | Self::Builds)
    }

    fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Containers => "Containers",
            Self::Images => "Images",
            Self::Volumes => "Volumes",
            Self::Networks => "Networks",
            Self::Builds => "Builds",
            Self::Settings => "Settings",
        }
    }
}

struct ListState<T> {
    query: String,
    selected: Option<T>,
}

impl<T> Default for ListState<T> {
    fn default() -> Self {
        Self {
            query: String::new(),
            selected: None,
        }
    }
}

enum Destination {
    List(MainPage),
    Run(Option<ImageId>),
    Project(ComposeProjectName),
    Container(Box<InspectionState>),
    Image(Detail<ImageId, ImageDetails>),
    Volume(Detail<VolumeName, VolumeDetails>),
    Network(Detail<NetworkId, NetworkSummary>),
}

impl Destination {
    fn parent(&self) -> MainPage {
        match self {
            Self::List(page) => *page,
            Self::Project(_) | Self::Container(_) | Self::Run(_) => MainPage::Containers,
            Self::Image(_) => MainPage::Images,
            Self::Volume(_) => MainPage::Volumes,
            Self::Network(_) => MainPage::Networks,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ReadGeneration {
    connection: crate::domain::ConnectionGeneration,
    selection: u64,
}

struct Detail<K, V> {
    key: K,
    generation: ReadGeneration,
    value: Option<V>,
    error: Option<String>,
}

impl<K: Eq, V> Detail<K, V> {
    fn new(key: K, generation: ReadGeneration) -> Self {
        Self {
            key,
            generation,
            value: None,
            error: None,
        }
    }

    fn complete(
        &mut self,
        generation: ReadGeneration,
        result: Result<V, crate::domain::GatewayError>,
        key: fn(&V) -> &K,
    ) {
        if self.generation != generation {
            return;
        }
        match result {
            Ok(value) if key(&value) == &self.key => self.value = Some(value),
            Ok(_) => {
                self.error =
                    Some("The Engine returned a different resource. Refresh the inventory.".into());
            }
            Err(error) => self.error = Some(error.safe_message.to_string()),
        }
    }
}

#[allow(clippy::struct_excessive_bools)]
pub(super) struct InspectionState {
    page_generation: u64,
    selection: ContainerSelection,
    running: bool,
    follow_logs: bool,
    details: Option<ContainerDetails>,
    logs: BoundedLogBuffer,
    stats: Arc<StatsHistory>,
    logs_ended: bool,
    logs_error: Option<String>,
    stats_ended: bool,
    reveal_environment: bool,
    logs_query: String,
    inspect_query: String,
    error: Option<String>,
    active_tab: InspectionTab,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum InspectionTab {
    Files,
    Terminal,
    Overview,
    Logs,
    Stats,
    Inspect,
}

impl InspectionTab {
    fn stack_name(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Files => "files",
            Self::Terminal => "terminal",
            Self::Logs => "logs",
            Self::Stats => "stats",
            Self::Inspect => "inspect",
        }
    }

    fn from_stack_name(value: Option<&str>) -> Option<Self> {
        match value {
            Some("overview") => Some(Self::Overview),
            Some("files") => Some(Self::Files),
            Some("terminal") => Some(Self::Terminal),
            Some("logs") => Some(Self::Logs),
            Some("stats") => Some(Self::Stats),
            Some("inspect") => Some(Self::Inspect),
            _ => None,
        }
    }
}

#[derive(Debug)]
enum AppMsg {
    Refresh,
    Settings(settings_view::Message),
    StoreChanged(Box<InventoryView>),
    SearchChanged(MainPage, String),
    OpenSearch(ConnectionGeneration, search::Key),
    WorkloadModeChanged(WorkloadMode),
    WorkloadStatusChanged(WorkloadStatus),
    SetProjectExpanded(ComposeProjectName, bool),
    ProjectLogsChanged,
    SelectProject(ComposeProjectName),
    OpenProjectResource(ConnectionGeneration, ComposeProjectName, ResourceLink),
    SelectContainer(ContainerId),
    Back,
    Batch(bulk::Message),
    RequestAction(ActionRequest),
    ConfirmRemoval,
    CancelRemoval,
    ActionCompleted(
        ConnectionGeneration,
        ActionRequest,
        BatchActionResult,
        Option<ComposeProjectName>,
    ),
    RequestProjectDeletion(ComposeProjectName),
    ProjectDeletionPlanReady(
        ComposeProjectName,
        Result<ComposeProjectDeletionPlan, crate::domain::GatewayError>,
    ),
    ConfirmProjectDeletion,
    CancelProjectDeletion,
    ProjectDeletionCompleted(ProjectDeletionResult),
    RetryProjectNetworks(u64),
    Dismiss(u64),
    NextNotice(u64),
    InspectionUpdate(ContainerObservation),
    InspectionUnavailable(ContainerSelection, crate::domain::GatewayError),
    SetLogFollow(bool),
    SetEnvironmentRevealed(u64, bool),
    CopyInspect(u64),
    SetInspectionQuery(InspectionTab, String),
    SetInspectionTab(InspectionTab),
    ClearInspectionLogs,
    ShowOverview,
    ReviewImages,
    ReviewVolumes,
    ShowContainers,
    OpenRun(Option<ImageId>),
    RunChanged,
    SubmitRun(crate::domain::run::RunRequest),
    RunFinished(ConnectionGeneration, crate::domain::run::RunOutcome),
    ShowImages,
    Registry(registry_view::Message),
    ImageUsageChanged(image_view::Usage),
    SelectImage(ImageId),
    ImageInspected(
        ReadGeneration,
        Result<ImageDetails, crate::domain::GatewayError>,
    ),
    TagImage(
        ConnectionGeneration,
        ImageId,
        crate::docker::registry::LocalTag,
    ),
    ImageTagged(
        ConnectionGeneration,
        ImageId,
        String,
        Result<(), crate::domain::GatewayError>,
    ),
    RequestImageRemoval(ImageId, String),
    ImageRemovalPlanReady(
        ImageId,
        String,
        Result<ImageRemovalPlan, crate::domain::GatewayError>,
    ),
    ConfirmImageRemoval,
    CancelImageRemoval,
    ImageRemovalCompleted(ImageRemovalResult),
    ShowNetworks,
    Build(build_form::Message),
    ShowBuilds,
    SelectBuild(crate::domain::builds::Attempt),
    ShowSettings,
    SelectNetwork(NetworkId),
    NetworkInspected(
        ReadGeneration,
        Result<NetworkSummary, crate::domain::GatewayError>,
    ),
    OpenNetworkMember(ReadGeneration, ContainerId),
    ShowVolumes,
    ChangeNetworkLink(ReadGeneration, crate::domain::NetworkLink),
    NetworkLinkChanged(
        ConnectionGeneration,
        crate::domain::NetworkLink,
        Result<(), crate::domain::GatewayError>,
    ),
    CreateNetwork(ConnectionGeneration, crate::domain::NewNetwork),
    NetworkCreated(
        ConnectionGeneration,
        Option<NetworkId>,
        String,
        Result<NetworkId, crate::domain::GatewayError>,
    ),
    CreateVolume(ConnectionGeneration, crate::domain::NewVolume),
    VolumeCreated(
        ReadGeneration,
        VolumeName,
        Result<crate::domain::VolumeSummary, crate::domain::GatewayError>,
    ),
    SelectVolume(VolumeName),
    VolumeInspected(
        ReadGeneration,
        Result<VolumeDetails, crate::domain::GatewayError>,
    ),
    RequestVolumeRemoval(VolumeName),
    VolumeRemovalPlanReady(
        VolumeName,
        Result<VolumeRemovalPlan, crate::domain::GatewayError>,
    ),
    ConfirmVolumeRemoval,
    CancelVolumeRemoval,
    VolumeRemovalCompleted(VolumeRemovalResult),
}

impl SimpleComponent for App {
    type Init = ();
    type Input = AppMsg;
    type Output = ();
    type Widgets = AppWidgets;
    type Root = adw::ApplicationWindow;

    fn init_root() -> Self::Root {
        adw::ApplicationWindow::builder()
            .title("Native Docker Desktop")
            .default_width(1280)
            .default_height(780)
            .build()
    }

    #[allow(clippy::too_many_lines)]
    fn init(
        (): Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("Tokio runtime creation must succeed"),
        );
        let store = InventoryStore::default();
        let mut updates = store.subscribe();
        let view = store.current();
        let synchronizer = Synchronizer::new(
            store.clone(),
            Arc::new(BollardGatewayFactory::default()),
            EndpointEnvironment::from_process(),
            Arc::new(SystemSocketProbe),
        );
        let runtime_guard = runtime.enter();
        let settings = settings_view::Settings::load();
        style::apply(settings.saved.appearance);
        let sync = synchronizer
            .start_with_preferences(settings.saved.endpoint(), settings.saved.auto_connect);
        drop(runtime_guard);

        let input_sender = sender.input_sender().clone();
        runtime.spawn(async move {
            while updates.changed().await.is_ok() {
                if input_sender
                    .send(AppMsg::StoreChanged(Box::new(updates.borrow().clone())))
                    .is_err()
                {
                    break;
                }
            }
        });

        // Serialize starts and stops. A delayed cancellation must never cancel a
        // subsequent selection, even when the user reopens the same container.
        let (observation, mut requests) = tokio::sync::watch::channel::<
            Option<(ConnectionGeneration, ContainerSelection, bool, bool)>,
        >(None);
        let observer = sync.clone();
        let input = sender.input_sender().clone();
        runtime.spawn(async move {
            while requests.changed().await.is_ok() {
                let request = requests.borrow_and_update().clone();
                let Some((generation, selection, running, follow)) = request else {
                    observer.cancel_container_observation().await;
                    continue;
                };
                match observer
                    .for_generation(generation)
                    .observe_container(selection.clone(), running, follow)
                    .await
                {
                    Ok(mut updates) => {
                        let input = input.clone();
                        tokio::spawn(async move {
                            while let Some(update) = updates.recv().await {
                                if input.send(AppMsg::InspectionUpdate(update)).is_err() {
                                    break;
                                }
                            }
                        });
                    }
                    Err(error) => {
                        let _ = input.send(AppMsg::InspectionUnavailable(selection, error));
                    }
                }
            }
        });

        let model = Self {
            workloads: complete_workload_tree(&view),
            view,
            settings,
            sync,
            runtime,
            destination: Destination::List(MainPage::Containers),
            origin: MainPage::Containers,
            project_origin: None,
            containers: ListState::default(),
            images: ListState::default(),
            registry: registry_view::Registry::default(),
            build_history: crate::domain::builds::History::default(),
            build_job: None,
            build_notice: String::new(),
            builds: ListState::default(),
            run: run_view::State::default(),
            image_usage: image_view::Usage::default(),
            volumes: ListState::default(),
            networks: ListState::default(),
            observation,
            workload_mode: WorkloadMode::default(),
            workload_status: WorkloadStatus::default(),
            expanded_projects: BTreeSet::new(),
            in_flight: BTreeSet::new(),
            batch: bulk::Batch::default(),
            pending_removal: None,
            pending_project_deletion: None,
            project_preparing: BTreeSet::new(),
            project_deleting: BTreeSet::new(),
            feedback: Feedback::default(),
            next_selection_generation: 0,
            image_in_flight: None,
            pending_image_removal: None,
            network_linking: false,
            network_creating: false,
            created_network: None,
            volume_in_flight: None,
            created_volume: None,
            pending_volume_removal: None,
        };
        let mut widgets = shell::build(root, &sender, store);
        <Self as SimpleComponent>::update_view(&model, &mut widgets, sender);
        ComponentParts { model, widgets }
    }

    #[allow(clippy::too_many_lines)]
    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        match message {
            AppMsg::Settings(message) => self.update_settings(message, &sender),
            AppMsg::Refresh if self.settings.paused => self.show_list(MainPage::Settings),
            AppMsg::Refresh => {
                let sync = self.sync.clone();
                self.runtime.spawn(async move { sync.refresh().await });
            }
            AppMsg::StoreChanged(view) => {
                if view.snapshot.generation
                    < self.view.snapshot.generation.max(self.settings.activated)
                {
                    return;
                }
                if view.snapshot.generation != self.view.snapshot.generation {
                    if view.endpoint != self.view.endpoint {
                        self.containers.query.clear();
                        self.images.query.clear();
                        self.volumes.query.clear();
                        self.networks.query.clear();
                        self.builds.query.clear();
                    }
                    self.registry.reset();
                    self.build_history.clear();
                    if let Some((_, token)) = self.build_job.take() {
                        token.cancel();
                    }
                    self.build_notice.clear();
                    self.builds.selected = None;
                    self.run = run_view::State::default();
                    self.sync = self.sync.for_generation(view.snapshot.generation);
                    self.batch = bulk::Batch::default();
                    self.in_flight.clear();
                    self.pending_removal = None;
                    self.pending_project_deletion = None;
                    if self.pending_image_removal.take().is_some() {
                        self.image_in_flight = None;
                    }
                    if self.pending_volume_removal.take().is_some() {
                        self.volume_in_flight = None;
                    }
                    self.feedback.clear();
                    self.project_origin = None;
                    self.back();
                    self.containers.selected = None;
                    self.images.selected = None;
                    self.volumes.selected = None;
                    self.network_linking = false;
                    self.network_creating = false;
                    self.created_network = None;
                    self.created_volume = None;
                    self.networks.selected = None;
                    self.expanded_projects.clear();
                }
                let mut refresh_network = None;
                if let Destination::Network(detail) = &self.destination {
                    let id = &detail.key;
                    let networks = &view.snapshot.networks;
                    if networks.freshness == crate::domain::ResourceFreshness::Fresh
                        && !networks.values.iter().any(|network| network.id == *id)
                    {
                        self.feedback.push(Notice::missing_network(id), &sender);
                    } else if networks.refreshed_at != self.view.snapshot.networks.refreshed_at {
                        refresh_network = Some(id.clone());
                    }
                }
                let connected = !matches!(self.view.connection, ConnectionState::Connected(_))
                    || self.view.snapshot.generation != view.snapshot.generation;
                let attachments_changed = if let Destination::Container(state) = &self.destination {
                    let id = &state.selection.container_id;
                    let before = self
                        .view
                        .snapshot
                        .containers
                        .values
                        .iter()
                        .find(|c| &c.id == id);
                    let after = view.snapshot.containers.values.iter().find(|c| &c.id == id);
                    before
                        .zip(after)
                        .is_some_and(|(a, b)| a.networks != b.networks)
                } else {
                    false
                };
                self.workloads = complete_workload_tree(&view);
                self.view = *view;
                if connected && matches!(self.destination, Destination::List(MainPage::Overview)) {
                    self.request_usage();
                }
                self.reconcile_selection(None);
                self.select_created_volume(&sender);
                if let Some(id) = refresh_network {
                    self.begin_network_inspection(id, &sender);
                }
                self.select_created_network(&sender);
                self.restart_inspection_if_state_changed(attachments_changed);
            }
            AppMsg::OpenSearch(generation, key) => {
                if !key.available(generation, &self.view.snapshot)
                    || generation < self.settings.activated
                {
                    self.feedback.push(Notice::missing_search_result(), &sender);
                    return;
                }
                self.show_list(key.page());
                match key {
                    search::Key::Project(name) => {
                        self.origin = MainPage::Containers;
                        self.containers.selected = None;
                        self.destination = Destination::Project(name);
                    }
                    search::Key::Container(id) => self.begin_inspection(id, false),
                    search::Key::Image(id) => self.begin_image_inspection(id, &sender),
                    search::Key::Volume(name) => self.begin_volume_inspection(name, &sender),
                    search::Key::Network(id) => self.begin_network_inspection(id, &sender),
                }
            }
            AppMsg::SearchChanged(page, query) => match page {
                MainPage::Settings | MainPage::Overview => {}
                MainPage::Containers => self.containers.query = query,
                MainPage::Images => self.images.query = query,
                MainPage::Builds => {
                    self.builds.query = query;
                    self.builds.selected = self.builds.selected.filter(|id| {
                        self.build_history
                            .records()
                            .iter()
                            .any(|r| r.id == *id && r.matches(&self.builds.query))
                    });
                }
                MainPage::Networks => {
                    self.networks.query = query;
                    self.reconcile_selection(Some(page));
                }
                MainPage::Volumes => {
                    self.volumes.query = query;
                    self.reconcile_selection(Some(page));
                }
            },
            AppMsg::WorkloadModeChanged(mode) => self.workload_mode = mode,
            AppMsg::WorkloadStatusChanged(status) => self.workload_status = status,
            AppMsg::SetProjectExpanded(project, expanded) => {
                if expanded {
                    self.expanded_projects.insert(project);
                } else {
                    self.expanded_projects.remove(&project);
                }
            }
            // The project widget reconciles the active log controls in update_view.
            AppMsg::ProjectLogsChanged => {}
            AppMsg::RunChanged => {
                if matches!(self.run, run_view::State::CreateFailed(_)) {
                    self.run = run_view::State::default();
                }
            }
            AppMsg::SubmitRun(request) => self.submit_run(request, &sender),
            AppMsg::RunFinished(generation, result) => {
                if generation == self.view.snapshot.generation {
                    self.finish_run(result, &sender);
                }
            }
            AppMsg::SelectProject(key) => {
                if self.has_project(&key) {
                    self.origin = self.destination.parent();
                    self.containers.selected = None;
                    self.destination = Destination::Project(key);
                }
            }
            AppMsg::OpenProjectResource(generation, key, link) => {
                if generation == self.view.snapshot.generation
                    && matches!(&self.destination, Destination::Project(project) if project == &key)
                    && self.can_mutate(link.category())
                    && project_resources(&self.view.snapshot, &key, link.category())
                        .iter()
                        .any(|row| row.link.as_ref() == Some(&link))
                {
                    match link {
                        ResourceLink::Network(id) => {
                            if !self.visible_network(&id) {
                                self.networks.query.clear();
                            }
                            self.begin_network_inspection(id, &sender);
                        }
                        ResourceLink::Volume(name) => {
                            if !self.visible_volume(&name) {
                                self.volumes.query.clear();
                            }
                            self.begin_volume_inspection(name, &sender);
                        }
                    }
                }
            }
            AppMsg::SelectContainer(id) => {
                self.begin_inspection(id, false);
            }
            AppMsg::Back => self.back(),
            AppMsg::Batch(message) => self.update_batch(message, &sender),
            AppMsg::RequestAction(request) if request.action == ActionKind::Restart => {
                if !self.confirmation_pending() && self.review_current(&request) {
                    self.batch.review = Some(request);
                }
            }
            AppMsg::RequestAction(request) if request.action == ActionKind::Remove => {
                if let [target] = &request.targets[..] {
                    if !self.confirmation_pending() && self.targets_available(&request.targets) {
                        self.pending_removal = Some(target.clone());
                    }
                }
            }
            AppMsg::RequestAction(request) => self.run_action(request, &sender),
            AppMsg::ConfirmRemoval => {
                if let Some(target) = self.pending_removal.take() {
                    self.run_action(
                        ActionRequest::new(ActionKind::Remove, vec![target]),
                        &sender,
                    );
                }
            }
            AppMsg::CancelRemoval => self.pending_removal = None,
            AppMsg::ActionCompleted(generation, request, result, project) => {
                if generation != self.view.snapshot.generation {
                    return;
                }
                for target in &request.targets {
                    self.in_flight.remove(&target.container_id);
                }
                if request.action == ActionKind::Restart {
                    if let Destination::Container(inspection) = &self.destination {
                        let id = &inspection.selection.container_id;
                        if request
                            .targets
                            .iter()
                            .any(|target| target.container_id == *id)
                        {
                            self.begin_inspection(id.clone(), inspection.follow_logs);
                        }
                    }
                }
                self.feedback
                    .push(Notice::action(&result, project), &sender);
            }
            AppMsg::RequestProjectDeletion(project) => {
                self.prepare_project_deletion(project, &sender);
            }
            AppMsg::ProjectDeletionPlanReady(project, result) => {
                self.project_preparing.remove(&project);
                match result {
                    Ok(plan) if plan.connection_generation == self.view.snapshot.generation => {
                        self.pending_project_deletion = Some(plan);
                    }
                    Ok(_) => {}
                    Err(error) => {
                        self.feedback.push(
                            Notice::error(
                                Target::Project(project.clone(), Vec::new()),
                                format!("Could not prepare deletion of {}", project.as_str()),
                                &error,
                            ),
                            &sender,
                        );
                    }
                }
            }
            AppMsg::ConfirmProjectDeletion => {
                if let Some(plan) = self.pending_project_deletion.take() {
                    self.run_project_deletion(plan, &sender);
                }
            }
            AppMsg::CancelProjectDeletion => self.pending_project_deletion = None,
            AppMsg::ProjectDeletionCompleted(result) => {
                for target in &result.plan.containers {
                    self.in_flight.remove(&target.container_id);
                }
                self.project_deleting.remove(&result.plan.project_key);
                self.feedback.push(Notice::project(result), &sender);
            }
            AppMsg::RetryProjectNetworks(id) => self.retry_project_networks(id, &sender),
            AppMsg::Dismiss(id) => self.feedback.dismiss(id),
            AppMsg::NextNotice(id) => self.feedback.next(id),
            AppMsg::InspectionUpdate(update) => self.apply_inspection_update(update),
            AppMsg::InspectionUnavailable(selection, error) => {
                if let Destination::Container(inspection) = &mut self.destination {
                    if inspection.selection == selection {
                        inspection.error = Some(error.safe_message.to_string());
                    }
                }
            }
            AppMsg::SetLogFollow(follow) => {
                if let Destination::Container(inspection) = &self.destination {
                    self.begin_inspection(inspection.selection.container_id.clone(), follow);
                }
            }
            AppMsg::SetEnvironmentRevealed(page, reveal) => {
                if let Destination::Container(inspection) = &mut self.destination {
                    if inspection.page_generation == page {
                        inspection.reveal_environment = reveal;
                    }
                }
            }
            AppMsg::CopyInspect(page) => {
                if let Destination::Container(inspection) = &self.destination {
                    if let Some(details) = inspection
                        .details
                        .as_ref()
                        .filter(|_| inspection.page_generation == page)
                    {
                        if let Some(display) = gtk::gdk::Display::default() {
                            display
                                .clipboard()
                                .set_text(details.inspect_json(inspection.reveal_environment));
                        }
                    }
                }
            }
            AppMsg::SetInspectionQuery(tab, query) => {
                if let Destination::Container(inspection) = &mut self.destination {
                    match tab {
                        InspectionTab::Logs => inspection.logs_query = query,
                        InspectionTab::Inspect => inspection.inspect_query = query,
                        _ => {}
                    }
                }
            }
            AppMsg::SetInspectionTab(tab) => {
                if let Destination::Container(inspection) = &mut self.destination {
                    inspection.active_tab = tab;
                }
            }
            AppMsg::ClearInspectionLogs => {
                if let Destination::Container(inspection) = &mut self.destination {
                    inspection.logs.clear();
                }
            }
            AppMsg::ShowOverview => {
                self.show_list(MainPage::Overview);
                self.request_usage();
            }
            AppMsg::ReviewImages => {
                self.images.query.clear();
                self.image_usage = image_view::Usage::Unused;
                self.show_list(MainPage::Images);
            }
            AppMsg::ReviewVolumes => {
                volume_view::UNATTACHED.clone_into(&mut self.volumes.query);
                self.show_list(MainPage::Volumes);
            }
            AppMsg::OpenRun(image) => {
                if matches!(self.run, run_view::State::Pending) {
                    return;
                }
                self.run = run_view::State::default();
                self.origin = self.destination.parent();
                self.images.selected.clone_from(&image);
                self.destination = Destination::Run(image);
            }
            AppMsg::ShowContainers => self.show_list(MainPage::Containers),
            AppMsg::Registry(msg) => self.registry_message(msg, &sender),
            AppMsg::ImageUsageChanged(usage) => self.image_usage = usage,
            AppMsg::ShowImages => self.show_list(MainPage::Images),
            AppMsg::ShowSettings => self.show_list(MainPage::Settings),
            AppMsg::ShowNetworks => self.show_list(MainPage::Networks),
            AppMsg::Build(message) => self.build_message(message, &sender),
            AppMsg::ShowBuilds => {
                self.show_list(MainPage::Builds);
                self.builds.selected = None;
            }
            AppMsg::SelectBuild(id) => {
                if self.destination.parent() == MainPage::Builds
                    && self
                        .build_history
                        .records()
                        .iter()
                        .any(|r| r.id == id && r.matches(&self.builds.query))
                {
                    self.builds.selected = Some(id);
                }
            }
            AppMsg::SelectNetwork(id) => self.begin_network_inspection(id, &sender),
            AppMsg::NetworkInspected(generation, result) => {
                if let Destination::Network(detail) = &mut self.destination {
                    detail.complete(generation, result, |network| &network.id);
                }
            }
            AppMsg::OpenNetworkMember(generation, id) => {
                if network_view::can_open(self, generation, &id) {
                    // A shared network can lead to another project's container.
                    self.origin = MainPage::Networks;
                    self.project_origin = None;
                    self.begin_inspection(id, false);
                }
            }
            AppMsg::ChangeNetworkLink(generation, link) => {
                if !network_view::can_change(self, generation, &link) {
                    self.feedback.push(
                        Notice::error(
                            Target::Global,
                            "Attachment change canceled".into(),
                            &crate::domain::NetworkLink::conflict(),
                        ),
                        &sender,
                    );
                    return;
                }
                self.network_linking = true;
                self.in_flight.insert(link.container.clone());
                let input = sender.input_sender().clone();
                let sync = self.sync.clone();
                self.runtime.spawn(async move {
                    let result = sync.change_network_link(link.clone()).await;
                    let _ = input.send(AppMsg::NetworkLinkChanged(
                        generation.connection,
                        link,
                        result,
                    ));
                });
            }
            AppMsg::NetworkLinkChanged(connection, link, result) => {
                if connection != self.view.snapshot.generation {
                    return;
                }
                self.network_linking = false;
                self.in_flight.remove(&link.container);
                self.feedback
                    .push(Notice::network_link(&link, result), &sender);
            }
            AppMsg::CreateNetwork(connection, request) => {
                if connection != self.view.snapshot.generation || !self.can_create_network() {
                    self.feedback.push(Notice::error(Target::Global, "Network creation canceled".into(),
                        &crate::domain::GatewayError::new(crate::domain::GatewayErrorKind::Conflict,
                        "The connection, inventory or active operation changed. Review Networks again.")), &sender);
                    return;
                }
                self.network_creating = true;
                self.created_network = None;
                let previous = self.networks.selected.clone();
                let input = sender.input_sender().clone();
                let sync = self.sync.clone();
                self.runtime.spawn(async move {
                    let name = request.name().to_owned();
                    let result = sync.create_network(request).await;
                    let _ = input.send(AppMsg::NetworkCreated(connection, previous, name, result));
                });
            }
            AppMsg::NetworkCreated(connection, previous, name, result) => {
                if connection != self.view.snapshot.generation {
                    return;
                }
                self.network_creating = false;
                match result {
                    Ok(id) => {
                        self.feedback
                            .push(Notice::network_created(&name, &id), &sender);
                        self.created_network = Some((previous, id));
                        self.select_created_network(&sender);
                    }
                    Err(error) => self.feedback.push(
                        Notice::error(
                            Target::Global,
                            format!("Could not confirm creation of {name}"),
                            &error,
                        ),
                        &sender,
                    ),
                }
            }
            AppMsg::CreateVolume(connection, request) => {
                if connection != self.view.snapshot.generation || !self.can_create_volume() {
                    self.feedback.push(Notice::error(Target::Global, "Volume creation canceled".into(),
                        &crate::domain::GatewayError::new(crate::domain::GatewayErrorKind::Conflict,
                        "The connection, inventory or active operation changed. Review Volumes again.")), &sender);
                    return;
                }
                let name = request.name().clone();
                self.volume_in_flight = Some(name.clone());
                let generation = ReadGeneration {
                    connection,
                    selection: self.next_selection_generation,
                };
                let input = sender.input_sender().clone();
                let sync = self.sync.clone();
                self.runtime.spawn(async move {
                    let result = sync.create_volume(request).await;
                    let _ = input.send(AppMsg::VolumeCreated(generation, name, result));
                });
            }
            AppMsg::VolumeCreated(generation, name, result) => {
                self.volume_in_flight = None;
                if generation.connection != self.view.snapshot.generation {
                    return;
                }
                match result {
                    Ok(volume) => {
                        self.feedback.push(Notice::volume_created(name), &sender);
                        self.created_volume = Some((generation, volume));
                        self.select_created_volume(&sender);
                    }
                    Err(error) => self.feedback.push(
                        Notice::error(
                            Target::Global,
                            format!("Could not confirm creation of {name}"),
                            &error,
                        ),
                        &sender,
                    ),
                }
            }
            AppMsg::ShowVolumes => self.show_list(MainPage::Volumes),
            AppMsg::SelectImage(image_id) => self.begin_image_inspection(image_id, &sender),
            AppMsg::ImageInspected(generation, result) => {
                if let Destination::Image(detail) = &mut self.destination {
                    detail.complete(generation, result, |value| &value.image_id);
                }
            }
            AppMsg::TagImage(generation, id, tag) => {
                if generation != self.view.snapshot.generation || !self.can_write_image() {
                    self.feedback.push(
                        Notice::error(
                            Target::Image(id),
                            "Tag cancelled".into(),
                            &crate::domain::GatewayError::new(
                                crate::domain::GatewayErrorKind::Conflict,
                                "Connection or inventory changed. Review the image again.",
                            ),
                        ),
                        &sender,
                    );
                    return;
                }
                self.image_in_flight = Some(id.clone());
                let input = sender.input_sender().clone();
                let sync = self.sync.clone();
                self.runtime.spawn(async move {
                    let result = sync.tag_image(&id, &tag).await;
                    let _ = input.send(AppMsg::ImageTagged(generation, id, tag.exact(), result));
                });
            }
            AppMsg::ImageTagged(generation, id, exact, result) => {
                self.image_in_flight = None;
                if generation == self.view.snapshot.generation {
                    self.feedback
                        .push(Notice::tagged(id, &exact, result), &sender);
                }
            }
            AppMsg::RequestImageRemoval(image_id, exact_reference) => {
                self.prepare_image_removal(image_id, exact_reference, &sender);
            }
            AppMsg::ImageRemovalPlanReady(image_id, reference, result) => match result {
                Ok(plan) if plan.connection_generation == self.view.snapshot.generation => {
                    self.pending_image_removal = Some(plan);
                }
                Ok(_) => self.image_in_flight = None,
                Err(error) => {
                    self.image_in_flight = None;
                    self.feedback.push(
                        Notice::error(
                            Target::Image(image_id.clone()),
                            format!("Could not prepare removal of {reference}"),
                            &error,
                        ),
                        &sender,
                    );
                }
            },
            AppMsg::ConfirmImageRemoval => {
                if let Some(plan) = self.pending_image_removal.take() {
                    self.run_image_removal(plan, &sender);
                }
            }
            AppMsg::CancelImageRemoval => {
                self.image_in_flight = None;
                self.pending_image_removal = None;
            }
            AppMsg::ImageRemovalCompleted(result) => {
                self.image_in_flight = None;
                self.feedback.push(Notice::image(&result), &sender);
            }
            AppMsg::SelectVolume(volume_name) => self.begin_volume_inspection(volume_name, &sender),
            AppMsg::VolumeInspected(generation, result) => {
                if let Destination::Volume(detail) = &mut self.destination {
                    detail.complete(generation, result, |value| &value.name);
                }
            }
            AppMsg::RequestVolumeRemoval(volume_name) => {
                self.prepare_volume_removal(volume_name, &sender);
            }
            AppMsg::VolumeRemovalPlanReady(volume_name, result) => match result {
                Ok(plan) if plan.connection_generation == self.view.snapshot.generation => {
                    self.pending_volume_removal = Some(plan);
                }
                Ok(_) => self.volume_in_flight = None,
                Err(error) => {
                    self.volume_in_flight = None;
                    self.feedback.push(
                        Notice::error(
                            Target::Volume(volume_name.clone()),
                            format!("Could not prepare removal of {volume_name}"),
                            &error,
                        ),
                        &sender,
                    );
                }
            },
            AppMsg::ConfirmVolumeRemoval => {
                if let Some(plan) = self.pending_volume_removal.take() {
                    if self.can_mutate(ResourceCategoryKind::Volumes) {
                        self.run_volume_removal(plan, &sender);
                    } else {
                        self.volume_in_flight = None;
                    }
                }
            }
            AppMsg::CancelVolumeRemoval => {
                self.volume_in_flight = None;
                self.pending_volume_removal = None;
            }
            AppMsg::VolumeRemovalCompleted(result) => {
                self.volume_in_flight = None;
                self.feedback.push(Notice::volume(&result), &sender);
            }
        }
        if !matches!(self.destination, Destination::List(MainPage::Images)) {
            self.registry.leave();
        }
        self.reconcile_batch();
    }

    #[allow(clippy::too_many_lines)]
    fn update_view(&self, widgets: &mut Self::Widgets, sender: ComponentSender<Self>) {
        widgets.reset_endpoint_filters(&self.view);
        widgets.engine.update(&self.view);
        let page = self.destination.parent();
        let showing_details = !matches!(self.destination, Destination::List(_));
        widgets.update_navigation(page, showing_details);
        if page != MainPage::Builds && self.build_history.records().is_empty() {
            widgets.build_details.discard_output();
        }
        widgets.registry.update(self, &sender);
        widgets.image_controls(page, self.registry.active);
        if self.view.remote() {
            widgets.registry.tabs.set_visible(false);
        }
        widgets
            .page_controls
            .set_visible(!showing_details || page.is_split());
        if showing_details {
            let parent = self
                .project_origin
                .as_ref()
                .map_or(self.origin.title(), ComposeProjectName::as_str);
            widgets.parent_link.set_label(parent);
            if let Some(label) = widgets.parent_link.child().and_downcast::<gtk::Label>() {
                label.set_max_width_chars(28);
                label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            }
            widgets
                .parent_link
                .set_tooltip_text(Some(&format!("Back to {parent} (Alt+Left)")));
        }
        widgets.feedback.update(self);
        widgets.batch.update(self, &widgets.window, &sender);
        present_image_removal_dialog(widgets, self.pending_image_removal.as_ref(), &sender);
        present_confirmation_dialogs(
            widgets,
            self.pending_removal.as_ref(),
            self.pending_project_deletion.as_ref(),
            &sender,
        );
        let previous = widgets.stack.visible_child_name();
        if !matches!(self.destination, Destination::Project(_)) {
            widgets.project.logs.stop();
            widgets.project.file.clear();
        }
        if previous.as_deref() == Some("inspection")
            && !matches!(self.destination, Destination::Container(_))
        {
            widgets.inspection.clear_sensitive_content();
        }
        if !matches!(self.destination, Destination::Run(_)) {
            if let Some(run) = widgets.run.take() {
                widgets.stack.remove(&run.root);
            }
        }
        match &self.destination {
            Destination::Run(image) => {
                widgets.resource.set_label("Run container");
                if let Some(id) = image {
                    widgets.images_list.remember(id);
                }
                let form = widgets.run.get_or_insert_with(|| {
                    let form = run_view::RunView::new(&self.view.snapshot, image.as_ref(), &sender);
                    widgets.stack.add_named(&form.root, Some("run"));
                    form
                });
                widgets.stack.set_visible_child_name("run");
                form.update(self);
                if previous.as_deref() != Some("run") {
                    form.focus();
                }
            }
            Destination::Container(inspection) => {
                let id = &inspection.selection.container_id;
                if self.project_origin.is_none() {
                    widgets
                        .containers_list
                        .remember(&WorkloadSelection::Container(id.clone()));
                }
                if let Some(summary) = self
                    .view
                    .snapshot
                    .containers
                    .values
                    .iter()
                    .find(|c| &c.id == id)
                {
                    let member = crate::domain::ContainerWorkload::new(
                        summary,
                        self.can_mutate(ResourceCategoryKind::Containers),
                    );
                    let name = member.display_name();
                    let breadcrumb = summary
                        .labels
                        .get(crate::domain::COMPOSE_PROJECT_LABEL)
                        .filter(|project| {
                            !project.trim().is_empty()
                                && self.origin == MainPage::Containers
                                && self.project_origin.is_none()
                        })
                        .map_or_else(
                            || name.to_owned(),
                            |project| format!("{project}   /   {name}"),
                        );
                    widgets.resource.set_label(&breadcrumb);
                    widgets.stack.set_visible_child_name("inspection");
                    widgets.inspection.update(
                        self,
                        inspection,
                        &member,
                        self.in_flight.contains(id),
                        matches!(self.view.connection, ConnectionState::Connected(_)),
                    );
                }
            }
            Destination::Project(key) => {
                if self.origin == MainPage::Overview {
                    widgets.overview.remember(key);
                } else {
                    widgets
                        .containers_list
                        .remember(&WorkloadSelection::Project(key.clone()));
                }
                widgets.resource.set_label(key.as_str());
                widgets.stack.set_visible_child_name("project");
                if let Some(group) = self
                    .workloads
                    .projects
                    .iter()
                    .find(|group| &group.key == key)
                {
                    widgets
                        .project
                        .update(group, self, &sender, previous.as_deref());
                }
            }
            Destination::Image(detail) => {
                let image_id = &detail.key;
                widgets.images_list.remember(image_id);
                widgets.stack.set_visible_child_name("image-details");
                let images = project_images(
                    &self.view.snapshot.images.values,
                    &self.view.snapshot.containers.values,
                );
                if let Some(image) = images.iter().find(|image| &image.image_id == image_id) {
                    widgets
                        .resource
                        .set_label(image.tags.first().map_or(image_id.as_str(), String::as_str));
                    widgets.image_details.update(image, detail, self, &sender);
                }
            }
            Destination::List(MainPage::Builds) => {
                widgets.stack.set_visible_child_name("builds");
                build_view::update(
                    self,
                    widgets,
                    previous.as_deref() != Some("builds"),
                    &sender,
                );
            }
            Destination::List(MainPage::Overview) => {
                widgets.stack.set_visible_child_name("overview");
                widgets
                    .overview
                    .update(self, &sender, previous.as_deref() == Some("project"));
            }
            Destination::List(MainPage::Settings) => {
                widgets.stack.set_visible_child_name("settings");
                widgets.settings.update(self);
            }
            Destination::List(MainPage::Containers) => {
                widgets.stack.set_visible_child_name("workloads");
                let can_delete_projects = self.can_delete_projects();
                let complete = &self.workloads;
                let visible = complete.filter(&self.containers.query, self.workload_status);
                widgets.set_count(
                    self.view.snapshot.containers.freshness,
                    visible.matching.total,
                    visible.inventory.total,
                    visible.filtered,
                );
                let had_focus = widgets.containers_list.focused();
                let rows = widgets.workloads.update(
                    complete,
                    &visible,
                    self.view.snapshot.containers.freshness,
                    self.workload_mode,
                    &self.expanded_projects,
                    &self.in_flight,
                    &self.batch.selection,
                    can_delete_projects,
                    &self.project_preparing,
                    &self.project_deleting,
                    &sender,
                );
                widgets.containers_list.restore(
                    rows,
                    self.containers
                        .selected
                        .clone()
                        .map(WorkloadSelection::Container)
                        .as_ref(),
                    had_focus,
                    previous.as_deref() != Some("workloads"),
                );
            }
            Destination::List(MainPage::Images) => {
                if previous.as_deref() == Some("overview") {
                    widgets.restore_image_filter(&self.images.query, self.image_usage);
                }
                widgets.stack.set_visible_child_name("images");

                let images = project_images(
                    &self.view.snapshot.images.values,
                    &self.view.snapshot.containers.values,
                );
                let had_focus = widgets.images_list.focused();
                let rows = widgets.images.update(&images, self, &sender);
                widgets.set_count(
                    self.view.snapshot.images.freshness,
                    rows.len(),
                    images.len(),
                    !self.images.query.trim().is_empty()
                        || self.image_usage != image_view::Usage::All,
                );
                widgets.images_list.restore(
                    rows,
                    self.images.selected.as_ref(),
                    had_focus,
                    previous.as_deref() != Some("images"),
                );
            }
            Destination::Network(_) | Destination::List(MainPage::Networks) => {
                widgets.networks_list.set_search(&self.networks.query);
                widgets.stack.set_visible_child_name("networks");
                network_view::update(
                    self,
                    widgets,
                    previous.as_deref() != Some("networks"),
                    &sender,
                );
            }
            Destination::Volume(_) | Destination::List(MainPage::Volumes) => {
                widgets.volumes_list.set_search(&self.volumes.query);
                widgets.stack.set_visible_child_name("volumes");
                present_volume_removal_dialog(
                    widgets,
                    self.pending_volume_removal.as_ref(),
                    &sender,
                );
                volume_view::update(
                    self,
                    widgets,
                    previous.as_deref() != Some("volumes"),
                    &sender,
                );
            }
        }
        let sampled = match self.destination {
            Destination::List(MainPage::Containers) => Some(&widgets.workloads),
            Destination::Project(_) => Some(&widgets.project.services),
            _ => None,
        };
        widgets.metrics.update(self, sampled);
        if showing_details
            && !matches!(self.destination, Destination::Run(_))
            && previous != widgets.stack.visible_child_name()
            && !(matches!(self.destination, Destination::Project(_))
                && previous.as_deref() == Some("inspection")
                && self.containers.selected.is_some())
        {
            widgets.parent_link.grab_focus();
        }
    }
}

impl App {
    fn next_read(&mut self) -> ReadGeneration {
        if let Destination::Project(key) = &self.destination {
            self.project_origin = Some(key.clone());
        }
        if let Destination::List(page) = self.destination {
            self.origin = page;
        }
        self.next_selection_generation += 1;
        ReadGeneration {
            connection: self.view.snapshot.generation,
            selection: self.next_selection_generation,
        }
    }

    fn can_create_network(&self) -> bool {
        !self.network_creating
            && !self.settings.switching()
            && self.view.snapshot.generation >= self.settings.activated
            && matches!(self.view.connection, ConnectionState::Connected(_))
            && self
                .view
                .snapshot
                .category_is_fresh(ResourceCategoryKind::Networks)
    }

    fn select_created_network(&mut self, sender: &ComponentSender<Self>) {
        // A refresh of the previous detail changes the read generation even
        // without user navigation. Compare its ID while waiting for the watch.
        let Some((previous, id)) = self.created_network.take() else {
            return;
        };
        if self.destination.parent() != MainPage::Networks || self.networks.selected != previous {
            return;
        }
        if !self
            .view
            .snapshot
            .networks
            .values
            .iter()
            .any(|net| net.id == id)
        {
            self.created_network = Some((previous, id));
            return;
        }
        self.project_origin = None;
        self.networks.query.clear();
        self.begin_network_inspection(id, sender);
    }

    fn can_create_volume(&self) -> bool {
        self.volume_in_flight.is_none()
            && !self.settings.switching()
            && self.view.snapshot.generation >= self.settings.activated
            && matches!(self.view.connection, ConnectionState::Connected(_))
            && self
                .view
                .snapshot
                .category_is_fresh(ResourceCategoryKind::Volumes)
    }

    fn select_created_volume(&mut self, sender: &ComponentSender<Self>) {
        // The inventory watch and the mutation response can reach GTK in either order.
        let Some((generation, volume)) = self.created_volume.take() else {
            return;
        };
        if generation.connection != self.view.snapshot.generation
            || generation.selection != self.next_selection_generation
            || self.destination.parent() != MainPage::Volumes
        {
            return;
        }
        if !self.view.snapshot.volumes.values.contains(&volume) {
            self.created_volume = Some((generation, volume));
            return;
        }
        self.project_origin = None;
        self.volumes.query.clear();
        self.begin_volume_inspection(volume.name, sender);
    }

    fn begin_volume_inspection(&mut self, volume_name: VolumeName, sender: &ComponentSender<Self>) {
        if !self
            .view
            .snapshot
            .volumes
            .values
            .iter()
            .any(|item| item.name == volume_name)
        {
            return;
        }
        let generation = self.next_read();
        if self.project_origin.is_none() {
            self.origin = MainPage::Volumes;
        }
        self.volumes.selected = Some(volume_name.clone());
        self.destination = Destination::Volume(Detail::new(volume_name.clone(), generation));
        let sync = self.sync.clone();
        let input = sender.input_sender().clone();
        self.runtime.spawn(async move {
            let result = sync.inspect_volume(volume_name).await;
            let _ = input.send(AppMsg::VolumeInspected(generation, result));
        });
    }

    fn prepare_volume_removal(&mut self, volume_name: VolumeName, sender: &ComponentSender<Self>) {
        if self.settings.switching() || self.volume_in_flight.is_some() {
            return;
        }
        self.volume_in_flight = Some(volume_name.clone());
        let sync = self.sync.clone();
        let input = sender.input_sender().clone();
        self.runtime.spawn(async move {
            let result = sync.prepare_volume_removal(volume_name.clone()).await;
            let _ = input.send(AppMsg::VolumeRemovalPlanReady(volume_name, result));
        });
    }

    fn run_volume_removal(&mut self, plan: VolumeRemovalPlan, sender: &ComponentSender<Self>) {
        let sync = self.sync.clone();
        let input = sender.input_sender().clone();
        self.runtime.spawn(async move {
            let result = sync.remove_volume(plan).await;
            let _ = input.send(AppMsg::VolumeRemovalCompleted(result));
        });
    }

    fn begin_image_inspection(&mut self, image_id: ImageId, sender: &ComponentSender<Self>) {
        if !self
            .view
            .snapshot
            .images
            .values
            .iter()
            .any(|item| item.id == image_id)
        {
            return;
        }
        let generation = self.next_read();
        self.images.selected = Some(image_id.clone());
        self.destination = Destination::Image(Detail::new(image_id.clone(), generation));
        let sync = self.sync.clone();
        let input = sender.input_sender().clone();
        self.runtime.spawn(async move {
            let result = sync.inspect_image(image_id).await;
            let _ = input.send(AppMsg::ImageInspected(generation, result));
        });
    }

    fn prepare_image_removal(
        &mut self,
        image_id: ImageId,
        exact_reference: String,
        sender: &ComponentSender<Self>,
    ) {
        if self.settings.switching() || self.image_in_flight.is_some() || self.registry.transferring
        {
            return;
        }
        self.image_in_flight = Some(image_id.clone());
        let sync = self.sync.clone();
        let input = sender.input_sender().clone();
        self.runtime.spawn(async move {
            let result = sync
                .prepare_image_removal(image_id.clone(), exact_reference.clone())
                .await;
            let _ = input.send(AppMsg::ImageRemovalPlanReady(
                image_id,
                exact_reference,
                result,
            ));
        });
    }

    fn run_image_removal(&mut self, plan: ImageRemovalPlan, sender: &ComponentSender<Self>) {
        let sync = self.sync.clone();
        let input = sender.input_sender().clone();
        self.runtime.spawn(async move {
            let result = sync.remove_image(plan).await;
            let _ = input.send(AppMsg::ImageRemovalCompleted(result));
        });
    }

    fn request_usage(&self) {
        if matches!(self.view.connection, ConnectionState::Connected(_))
            && matches!(self.view.disk_usage, crate::domain::UsageState::Unrequested)
        {
            let sync = self.sync.clone();
            let generation = self.view.snapshot.generation;
            self.runtime
                .spawn(async move { sync.overview_opened(generation).await });
        }
    }

    fn show_list(&mut self, page: MainPage) {
        if matches!(self.destination, Destination::Container(_)) {
            self.observation.send_replace(None);
        }
        self.project_origin = None;
        self.destination = Destination::List(page);
    }

    fn has_project(&self, key: &ComposeProjectName) -> bool {
        self.view.snapshot.containers.values.iter().any(|c| {
            c.labels
                .get(crate::domain::COMPOSE_PROJECT_LABEL)
                .is_some_and(|label| label == key.as_str())
        })
    }

    fn back(&mut self) {
        if matches!(self.destination, Destination::List(MainPage::Builds)) {
            self.builds.selected = None;
        }
        if let Some(key) = self
            .project_origin
            .take()
            .filter(|key| self.has_project(key))
        {
            self.observation.send_replace(None);
            self.destination = Destination::Project(key);
            return;
        }
        if matches!(self.destination, Destination::Project(_)) {
            self.containers.selected = None;
        }
        if !matches!(self.destination, Destination::List(_)) {
            self.show_list(self.origin);
        }
    }

    fn confirmation_pending(&self) -> bool {
        self.batch.review.is_some()
            || self.pending_removal.is_some()
            || self.pending_project_deletion.is_some()
            || !self.project_preparing.is_empty()
    }

    fn targets_available(&self, targets: &[ContainerTarget]) -> bool {
        if let Destination::Container(inspection) = &self.destination {
            if !matches!(targets, [target] if target.container_id == inspection.selection.container_id)
            {
                return false;
            }
        }
        self.can_mutate(ResourceCategoryKind::Containers)
            && targets
                .iter()
                .all(|target| !self.in_flight.contains(&target.container_id))
    }

    fn run_action(&mut self, request: ActionRequest, sender: &ComponentSender<Self>) {
        if request.targets.is_empty() || !self.targets_available(&request.targets) {
            return;
        }
        self.in_flight.extend(
            request
                .targets
                .iter()
                .map(|target| target.container_id.clone()),
        );
        let sync = self.sync.clone();
        let input_sender = sender.input_sender().clone();
        let project = match &self.destination {
            Destination::Project(key) => Some(key.clone()),
            _ => self.project_origin.clone(),
        };
        let generation = self.view.snapshot.generation;
        self.runtime.spawn(async move {
            let result = sync.perform(request.clone()).await;
            let _ = input_sender.send(AppMsg::ActionCompleted(
                generation, request, result, project,
            ));
        });
    }

    fn prepare_project_deletion(
        &mut self,
        project: ComposeProjectName,
        sender: &ComponentSender<Self>,
    ) {
        if !self.can_delete_projects()
            || self.confirmation_pending()
            || self.project_deleting.contains(&project)
        {
            return;
        }
        self.project_preparing.insert(project.clone());
        let sync = self.sync.clone();
        let input_sender = sender.input_sender().clone();
        self.runtime.spawn(async move {
            let result = sync.prepare_project_deletion(project.clone()).await;
            let _ = input_sender.send(AppMsg::ProjectDeletionPlanReady(project, result));
        });
    }

    fn run_project_deletion(
        &mut self,
        plan: ComposeProjectDeletionPlan,
        sender: &ComponentSender<Self>,
    ) {
        if !self.can_delete_projects()
            || plan
                .containers
                .iter()
                .any(|target| self.in_flight.contains(&target.container_id))
            || !self.project_deleting.insert(plan.project_key.clone())
        {
            return;
        }
        self.in_flight.extend(
            plan.containers
                .iter()
                .map(|target| target.container_id.clone()),
        );
        let sync = self.sync.clone();
        let input_sender = sender.input_sender().clone();
        self.runtime.spawn(async move {
            let result = sync.delete_project(plan).await;
            let _ = input_sender.send(AppMsg::ProjectDeletionCompleted(result));
        });
    }

    fn can_mutate(&self, resource: ResourceCategoryKind) -> bool {
        !self.settings.switching()
            && self.view.snapshot.generation >= self.settings.activated
            && matches!(self.view.connection, ConnectionState::Connected(_))
            && self
                .view
                .snapshot
                .category_is_fresh(ResourceCategoryKind::Containers)
            && self.view.snapshot.category_is_fresh(resource)
    }

    fn can_delete_projects(&self) -> bool {
        self.can_mutate(ResourceCategoryKind::Networks)
    }

    fn retry_project_networks(&mut self, id: u64, sender: &ComponentSender<Self>) {
        if !self.can_delete_projects() {
            return;
        }
        let Some(previous) = self.feedback.retry(id) else {
            return;
        };
        if previous.plan.connection_generation != self.view.snapshot.generation
            || previous.remaining_retry_targets.is_empty()
            || !self
                .project_deleting
                .insert(previous.plan.project_key.clone())
        {
            return;
        }
        let plan = previous.plan.clone();
        let targets = previous.remaining_retry_targets.clone();
        let sync = self.sync.clone();
        let input_sender = sender.input_sender().clone();
        self.runtime.spawn(async move {
            let result = sync.retry_project_networks(plan, targets).await;
            let _ = input_sender.send(AppMsg::ProjectDeletionCompleted(result));
        });
    }

    fn begin_network_inspection(&mut self, id: NetworkId, sender: &ComponentSender<Self>) {
        if !self
            .view
            .snapshot
            .networks
            .values
            .iter()
            .any(|n| n.id == id)
        {
            return;
        }
        let generation = self.next_read();
        if self.project_origin.is_none() {
            self.origin = MainPage::Networks;
        }
        self.networks.selected = Some(id.clone());
        self.destination = Destination::Network(Detail::new(id.clone(), generation));
        let sync = self.sync.clone();
        let input = sender.input_sender().clone();
        self.runtime.spawn(async move {
            let result = sync.inspect_network(generation.connection, id).await;
            let _ = input.send(AppMsg::NetworkInspected(generation, result));
        });
    }

    fn visible_network(&self, id: &NetworkId) -> bool {
        network_view::selected_network(
            &self.view.snapshot.networks.values,
            id,
            &self.networks.query,
        )
        .is_some()
    }

    fn visible_volume(&self, name: &VolumeName) -> bool {
        let snapshot = &self.view.snapshot;
        if self.volumes.query.trim().is_empty() {
            return snapshot.volumes.values.iter().any(|v| &v.name == name);
        }
        let views = project_volumes(&snapshot.volumes.values, &snapshot.containers.values);
        volume_view::filter_volumes(&views, &self.volumes.query, snapshot.containers.freshness)
            .iter()
            .any(|v| &v.summary.name == name)
    }

    fn reconcile_selection(&mut self, changed_filter: Option<MainPage>) {
        let snapshot = &self.view.snapshot;
        self.containers.selected = self
            .containers
            .selected
            .take()
            .filter(|id| snapshot.containers.values.iter().any(|c| &c.id == id));
        self.images.selected = self
            .images
            .selected
            .take()
            .filter(|id| snapshot.images.values.iter().any(|i| &i.id == id));
        self.volumes.selected = self.volumes.selected.take().filter(|name| {
            snapshot.volumes.values.iter().any(|v| &v.name == name)
                && (changed_filter != Some(MainPage::Volumes) || self.visible_volume(name))
        });
        self.networks.selected = self.networks.selected.take().filter(|id| {
            snapshot.networks.values.iter().any(|n| &n.id == id)
                && (changed_filter != Some(MainPage::Networks) || self.visible_network(id))
        });
        if self
            .project_origin
            .as_ref()
            .is_some_and(|key| !self.has_project(key))
        {
            self.project_origin = None;
        }
        let missing = match &self.destination {
            Destination::Project(key) => !self.has_project(key),
            Destination::List(_) | Destination::Run(_) => false,
            Destination::Container(_) => self.containers.selected.is_none(),
            Destination::Image(_) => self.images.selected.is_none(),
            Destination::Volume(_) => self.volumes.selected.is_none(),
            Destination::Network(_) => self.networks.selected.is_none(),
        };
        if missing {
            self.back();
        }
        self.expanded_projects.retain(|project| {
            self.view
                .snapshot
                .containers
                .values
                .iter()
                .any(|container| {
                    container
                        .labels
                        .get(crate::domain::COMPOSE_PROJECT_LABEL)
                        .is_some_and(|value| value == project.as_str())
                })
        });
    }

    fn begin_inspection(&mut self, container_id: ContainerId, follow_logs: bool) {
        let Some(container) = self
            .view
            .snapshot
            .containers
            .values
            .iter()
            .find(|container| container.id == container_id)
        else {
            return;
        };
        let running = matches!(container.state, crate::domain::ContainerState::Running);
        self.containers.selected = Some(container_id.clone());
        let selection = ContainerSelection {
            container_id,
            generation: self.next_read().selection,
        };
        if let Destination::Container(state) = &mut self.destination {
            if state.selection.container_id == selection.container_id {
                state.restart(selection.clone(), running, follow_logs);
                self.observation.send_replace(Some((
                    self.view.snapshot.generation,
                    selection,
                    running,
                    state.follow_logs,
                )));
                return;
            }
        }
        self.destination = Destination::Container(Box::new(InspectionState::new(
            selection.clone(),
            running,
            follow_logs,
        )));
        self.observation.send_replace(Some((
            self.view.snapshot.generation,
            selection,
            running,
            follow_logs && running,
        )));
    }

    fn restart_inspection_if_state_changed(&mut self, attachments_changed: bool) {
        let Destination::Container(inspection) = &self.destination else {
            return;
        };
        let id = inspection.selection.container_id.clone();
        let running = self
            .view
            .snapshot
            .containers
            .values
            .iter()
            .find(|container| container.id == id)
            .is_some_and(|container| {
                matches!(container.state, crate::domain::ContainerState::Running)
            });
        if running != inspection.running || attachments_changed {
            self.begin_inspection(id, inspection.follow_logs);
        }
    }

    fn apply_inspection_update(&mut self, update: ContainerObservation) {
        let Destination::Container(inspection) = &mut self.destination else {
            return;
        };
        inspection.apply(update);
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.sync.cancel();
        self.runtime.block_on(self.sync.finish_sessions());
    }
}

fn complete_workload_tree(view: &InventoryView) -> WorkloadTree {
    let connected = matches!(view.connection, ConnectionState::Connected(_));
    classify_workloads(
        &view.snapshot.containers.values,
        actions_available(view.snapshot.containers.freshness, connected),
    )
}

fn present_confirmation_dialogs(
    widgets: &mut AppWidgets,
    container_target: Option<&ContainerTarget>,
    project_plan: Option<&ComposeProjectDeletionPlan>,
    sender: &ComponentSender<App>,
) {
    if let Some(plan) = project_plan {
        widgets.presented_removal = None;
        if widgets.presented_project_deletion.as_ref() == Some(&plan.project_key) {
            return;
        }
        widgets.presented_project_deletion = Some(plan.project_key.clone());
        let containers = plan
            .containers
            .iter()
            .map(|target| {
                format!(
                    "{} ({})",
                    target.display_name,
                    target.container_id.display_short()
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let networks = plan
            .networks
            .iter()
            .map(|target| {
                format!(
                    "{} ({})",
                    target.display_name,
                    target.network_id.display_short()
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let dialog = adw::MessageDialog::new(
            Some(&widgets.window),
            Some(&format!(
                "Delete Compose project ‘{}’?",
                plan.project_key.as_str()
            )),
            Some(&format!(
                "Containers to stop and remove: {}. Compose-labelled networks to remove after all containers are absent: {}. Volumes, images, external networks, unlabelled networks, and unrelated resources will be preserved.",
                if containers.is_empty() {
                    "none"
                } else {
                    &containers
                },
                if networks.is_empty() {
                    "none"
                } else {
                    &networks
                },
            )),
        );
        dialog.add_responses(&[("cancel", "Cancel"), ("delete", "Delete project")]);
        dialog.set_close_response("cancel");
        dialog.set_default_response(Some("cancel"));
        dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        let input = sender.input_sender().clone();
        dialog.connect_response(None, move |dialog, response| {
            let message = if response == "delete" {
                AppMsg::ConfirmProjectDeletion
            } else {
                AppMsg::CancelProjectDeletion
            };
            let _ = input.send(message);
            dialog.close();
        });
        dialog.present();
        return;
    }
    widgets.presented_project_deletion = None;
    let Some(target) = container_target else {
        widgets.presented_removal = None;
        return;
    };
    if widgets.presented_removal.as_ref() == Some(&target.container_id) {
        return;
    }
    widgets.presented_removal = Some(target.container_id.clone());
    let dialog = adw::MessageDialog::new(
        Some(&widgets.window),
        Some(&format!("Remove container ‘{}’?", target.display_name)),
        Some(&format!(
            "This removes only container {}. Volumes are preserved.",
            target.container_id.display_short()
        )),
    );
    dialog.add_responses(&[("cancel", "Cancel"), ("remove", "Remove container")]);
    dialog.set_close_response("cancel");
    dialog.set_default_response(Some("cancel"));
    dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    let input = sender.input_sender().clone();
    dialog.connect_response(None, move |dialog, response| {
        let message = if response == "remove" {
            AppMsg::ConfirmRemoval
        } else {
            AppMsg::CancelRemoval
        };
        let _ = input.send(message);
        dialog.close();
    });
    dialog.present();
}

fn present_image_removal_dialog(
    widgets: &mut AppWidgets,
    plan: Option<&ImageRemovalPlan>,
    sender: &ComponentSender<App>,
) {
    let Some(plan) = plan else {
        widgets.presented_image_removal = None;
        return;
    };
    let presented = (plan.image_id.clone(), plan.exact_reference.clone());
    if widgets.presented_image_removal.as_ref() == Some(&presented) {
        return;
    }
    widgets.presented_image_removal = Some(presented);
    let references = if plan.known_references.is_empty() {
        "No running or stopped container references were found in the refreshed inventory."
            .to_owned()
    } else {
        format!(
            "Known container references: {}.",
            plan.known_references
                .iter()
                .map(|reference| reference.display_name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let dialog = adw::MessageDialog::new(
        Some(&widgets.window),
        Some(&format!(
            "Remove image reference ‘{}’?",
            plan.exact_reference
        )),
        Some(&format!(
            "Exact image ID: {}. {references} Docker will remove without force and will not prune parent images. If this image has other tags, removing this reference may only untag it.",
            plan.image_id.as_str()
        )),
    );
    dialog.add_responses(&[("cancel", "Cancel"), ("remove", "Remove reference")]);
    dialog.set_close_response("cancel");
    dialog.set_default_response(Some("cancel"));
    dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    let input = sender.input_sender().clone();
    dialog.connect_response(None, move |dialog, response| {
        let message = if response == "remove" {
            AppMsg::ConfirmImageRemoval
        } else {
            AppMsg::CancelImageRemoval
        };
        let _ = input.send(message);
        dialog.close();
    });
    dialog.present();
}

fn present_volume_removal_dialog(
    widgets: &mut AppWidgets,
    plan: Option<&VolumeRemovalPlan>,
    sender: &ComponentSender<App>,
) {
    let Some(plan) = plan else {
        widgets.presented_volume_removal = None;
        return;
    };
    if widgets.presented_volume_removal.as_ref() == Some(&plan.volume_name) {
        return;
    }
    widgets.presented_volume_removal = Some(plan.volume_name.clone());
    let dialog = adw::MessageDialog::new(
        Some(&widgets.window),
        Some(&format!(
            "Permanently remove volume ‘{}’?",
            plan.volume_name
        )),
        Some(
            "All data stored in this named volume will be permanently lost. Docker will not be forced. Type the exact volume name to enable removal.",
        ),
    );
    dialog.add_responses(&[("cancel", "Cancel"), ("remove", "Remove volume")]);
    dialog.set_close_response("cancel");
    dialog.set_default_response(Some("cancel"));
    dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    dialog.set_response_enabled("remove", false);
    let confirmation = gtk::Entry::new();
    confirmation.set_placeholder_text(Some(plan.volume_name.as_str()));
    confirmation.update_property(&[gtk::accessible::Property::Label(
        "Type the exact volume name to confirm permanent removal",
    )]);
    let plan_for_entry = plan.clone();
    let dialog_for_entry = dialog.clone();
    confirmation.connect_changed(move |entry| {
        dialog_for_entry.set_response_enabled(
            "remove",
            plan_for_entry.confirmation_matches(entry.text().as_str()),
        );
    });
    dialog.set_extra_child(Some(&confirmation));
    let input = sender.input_sender().clone();
    dialog.connect_response(None, move |dialog, response| {
        let message = if response == "remove" {
            AppMsg::ConfirmVolumeRemoval
        } else {
            AppMsg::CancelVolumeRemoval
        };
        let _ = input.send(message);
        dialog.close();
    });
    dialog.present();
}

impl InspectionState {
    fn new(selection: ContainerSelection, running: bool, follow_logs: bool) -> Self {
        let page_generation = selection.generation;
        Self {
            selection,
            page_generation,
            running,
            follow_logs: follow_logs && running,
            details: None,
            logs: BoundedLogBuffer::default(),
            stats: Arc::default(),
            logs_ended: false,
            logs_error: None,
            stats_ended: !running,
            reveal_environment: false,
            logs_query: String::new(),
            inspect_query: String::new(),
            error: None,
            active_tab: InspectionTab::Overview,
        }
    }

    // Restart the streams with a fresh token. The same container still owns
    // the open page, its displayed details, filters and viewport.
    fn restart(&mut self, selection: ContainerSelection, running: bool, follow: bool) {
        self.selection = selection;
        self.running = running;
        self.follow_logs = follow && running;
        self.logs.clear();
        self.logs_ended = false;
        self.logs_error = None;
        self.stats = Arc::default();
        self.stats_ended = !running;
        self.error = None;
    }

    fn apply(&mut self, update: ContainerObservation) {
        if self.selection != update.selection {
            return;
        }
        match update.event {
            ContainerObservationEvent::Details(result) => match result {
                Ok(details) if details.id == self.selection.container_id => {
                    self.details = Some(details);
                }
                Ok(_) => {
                    self.error = Some(
                        "The Engine returned a different container. Refresh the inventory.".into(),
                    );
                }
                Err(error) => self.error = Some(error.safe_message.to_string()),
            },
            ContainerObservationEvent::Log(result) => match result {
                Ok(record) => self.logs.push(record),
                Err(error) => self.logs_error = Some(error.safe_message.to_string()),
            },
            ContainerObservationEvent::Stats(result) if self.running => match result {
                Ok(stats) => self.stats = stats,
                Err(error) => {
                    self.error = Some(error.safe_message.to_string());
                    self.stats_ended = true;
                }
            },
            ContainerObservationEvent::Stats(_) => {}
            ContainerObservationEvent::LogsEnded => self.logs_ended = true,
            ContainerObservationEvent::StatsEnded => self.stats_ended = true,
        }
    }
}

fn format_ports(ports: &[crate::domain::PortBinding]) -> String {
    if ports.is_empty() {
        return "No published or exposed ports.".to_owned();
    }
    ports
        .iter()
        .map(|port| {
            format!(
                "{}{} → {}{}",
                port.host_ip
                    .as_deref()
                    .map_or(String::new(), |value| format!("{value}:")),
                port.public_port
                    .map_or_else(|| "unpublished".to_owned(), |value| value.to_string()),
                port.private_port,
                port.protocol
                    .as_deref()
                    .map_or(String::new(), |value| format!("/{value}"))
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn format_mounts(details: &ContainerDetails) -> String {
    if details.mounts.is_empty() {
        return "No mounts.".to_owned();
    }
    details
        .mounts
        .iter()
        .map(|mount| {
            format!(
                "{} → {} · {} · {}",
                mount.source.as_deref().unwrap_or("unavailable"),
                mount.destination.as_deref().unwrap_or("unavailable"),
                mount.mount_type.as_deref().unwrap_or("unknown"),
                mount
                    .writable
                    .map_or("access unavailable", |value| if value {
                        "read-write"
                    } else {
                        "read-only"
                    })
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn format_networks(details: &ContainerDetails) -> String {
    if details.networks.is_empty() {
        return "No networks.".to_owned();
    }
    details
        .networks
        .iter()
        .map(|network| {
            format!(
                "{} · IPv4: {} · IPv6: {}",
                network.name,
                network
                    .ipv4_address
                    .as_deref()
                    .filter(|value| !value.is_empty())
                    .unwrap_or("unavailable"),
                network
                    .ipv6_address
                    .as_deref()
                    .filter(|value| !value.is_empty())
                    .unwrap_or("unavailable")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn format_labels(labels: &crate::domain::Labels) -> String {
    if labels.is_empty() {
        return "No labels.".to_owned();
    }
    labels
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn filter_text(text: &str, query: &str) -> String {
    let query = query.trim().to_ascii_lowercase();
    if query.is_empty() {
        return text.to_owned();
    }
    let matching = text
        .lines()
        .filter(|line| line.to_ascii_lowercase().contains(&query))
        .collect::<Vec<_>>()
        .join("\n");
    if matching.is_empty() {
        "No raw inspect JSON lines match the filter.".to_owned()
    } else {
        matching
    }
}

fn connection_text(connection: &ConnectionState) -> String {
    match connection {
        ConnectionState::Connecting => "Connecting to Docker Engine…".to_owned(),
        ConnectionState::Connected(info) => format!(
            "Connected to Docker {} (API {}) at {}",
            info.engine_version, info.api_version, info.endpoint_display
        ),
        ConnectionState::Reconnecting {
            attempt,
            last_error,
        } => {
            format!(
                "{} Reconnecting (attempt {attempt})…",
                last_error.safe_message
            )
        }
        ConnectionState::Disconnected(error) => error.safe_message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{ContainerSelection, InspectionTab};
    use crate::domain::ContainerId;

    #[test]
    fn stats_reset_on_generation_change_and_reject_other_selections() {
        use super::{
            ContainerObservation, ContainerObservationEvent, InspectionState, StatsHistory,
        };
        let first = ContainerSelection {
            container_id: ContainerId::new("api").unwrap(),
            generation: 1,
        };
        let mut current = InspectionState::new(first.clone(), true, false);
        let mut history = StatsHistory::default();
        history.push(crate::domain::ContainerStatsSample::default());
        let update = ContainerObservation {
            selection: first.clone(),
            event: ContainerObservationEvent::Stats(Ok(history.into())),
        };
        current.apply(update.clone());
        assert_eq!(current.stats.points().len(), 1);
        current.restart(
            ContainerSelection {
                generation: 2,
                ..first
            },
            true,
            false,
        );
        current.apply(update.clone());
        assert!(current.stats.points().is_empty());
        let mut other = InspectionState::new(
            ContainerSelection {
                container_id: ContainerId::new("db").unwrap(),
                generation: 1,
            },
            true,
            false,
        );
        other.apply(update);
        assert!(other.stats.points().is_empty());
    }

    #[test]
    fn switching_replicas_and_stopping_rejects_late_observations() {
        use super::{ContainerObservation, ContainerObservationEvent, InspectionState};

        let replica = |id: &str, generation| ContainerSelection {
            container_id: ContainerId::new(id).expect("fixture ID"),
            generation,
        };
        let ended = |selection| ContainerObservation {
            selection,
            event: ContainerObservationEvent::LogsEnded,
        };
        let first = replica("api-1", 1);
        let second = replica("api-2", 2);
        let mut current = InspectionState::new(second.clone(), true, true);
        current.apply(ended(first));
        assert!(!current.logs_ended);
        assert!(!current.reveal_environment);
        current.active_tab = InspectionTab::Inspect;
        current.inspect_query = "Mounts".into();
        current.logs_query = "GET".into();
        let stopped = replica("api-2", 3);
        current.restart(stopped.clone(), false, true);
        current.apply(ended(second));
        assert!(!current.logs_ended);
        assert!(!current.follow_logs);
        assert!(current.stats_ended);
        assert_eq!(current.page_generation, 2);
        assert_eq!(current.active_tab, InspectionTab::Inspect);
        assert_eq!(current.inspect_query, "Mounts");
        assert_eq!(current.logs_query, "GET");
        current.apply(ended(stopped));
        assert!(current.logs_ended);
    }

    #[test]
    fn inspect_rejects_late_replies_and_wrong_identity() {
        use super::{Detail, ReadGeneration};
        use crate::domain::ConnectionGeneration;

        let current = ReadGeneration {
            connection: ConnectionGeneration(2),
            selection: 4,
        };
        let mut detail = Detail::new("redis", current);
        for stale in [
            ReadGeneration {
                selection: 3,
                ..current
            },
            ReadGeneration {
                connection: ConnectionGeneration(1),
                ..current
            },
        ] {
            detail.complete(stale, Ok(("redis", "old")), |reply| &reply.0);
            assert!(detail.value.is_none());
            assert!(detail.error.is_none());
        }
        detail.complete(current, Ok(("redis", "current")), |reply| &reply.0);
        assert_eq!(detail.value, Some(("redis", "current")));
        let mut other = Detail::new("worker", current);
        other.complete(current, Ok(("redis", "current")), |reply| &reply.0);
        assert!(other.value.is_none());
        assert!(other.error.is_some());
    }

    #[test]
    fn inspection_tab_names_round_trip() {
        for tab in [
            InspectionTab::Overview,
            InspectionTab::Logs,
            InspectionTab::Stats,
            InspectionTab::Files,
            InspectionTab::Terminal,
            InspectionTab::Inspect,
        ] {
            assert_eq!(
                InspectionTab::from_stack_name(Some(tab.stack_name())),
                Some(tab)
            );
        }
    }
}
