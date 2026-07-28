use crate::{
    docker::{BollardGatewayFactory, EndpointEnvironment, EndpointSettings, SystemSocketProbe},
    domain::{
        ActionKind, ActionRequest, BatchActionResult, BatchOverall, ComposeProjectGroup,
        ComposeProjectName, ConnectionState, ContainerId, ContainerTarget, ContainerWorkload,
        WorkloadTree, actions_available, classify_workloads, filter_workloads,
    },
    sync::{InventoryStore, InventoryView, SyncHandle, Synchronizer},
};
use relm4::adw::prelude::*;
use relm4::{adw, gtk, prelude::*};
use std::{collections::BTreeSet, sync::Arc};

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_target(false)
        .init();
    RelmApp::new("io.github.native_docker_desktop").run::<App>(());
}

struct App {
    view: InventoryView,
    sync: SyncHandle,
    runtime: Arc<tokio::runtime::Runtime>,
    query: String,
    expanded_projects: BTreeSet<ComposeProjectName>,
    selected_container: Option<ContainerId>,
    in_flight: BTreeSet<ContainerId>,
    pending_removal: Option<ContainerTarget>,
    last_result: Option<BatchActionResult>,
}

#[derive(Debug)]
enum AppMsg {
    Refresh,
    StoreChanged(Box<InventoryView>),
    SearchChanged(String),
    SetProjectExpanded(ComposeProjectName, bool),
    SelectContainer(ContainerId),
    RequestAction(ActionRequest),
    ConfirmRemoval,
    CancelRemoval,
    ActionCompleted(ActionRequest, BatchActionResult),
}

struct AppWidgets {
    connection: gtk::Label,
    result: gtk::Label,
    confirmation: gtk::Box,
    scroll: gtk::ScrolledWindow,
    workloads: gtk::Box,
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
            .default_width(1080)
            .default_height(720)
            .build()
    }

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
        let view = store.current();
        let synchronizer = Synchronizer::new(
            store.clone(),
            Arc::new(BollardGatewayFactory::default()),
            EndpointEnvironment::from_process(),
            Arc::new(SystemSocketProbe),
        );
        let runtime_guard = runtime.enter();
        let sync = synchronizer.start(EndpointSettings::default());
        drop(runtime_guard);

        let mut updates = store.subscribe();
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

        let model = Self {
            view,
            sync,
            runtime,
            query: String::new(),
            expanded_projects: BTreeSet::new(),
            selected_container: None,
            in_flight: BTreeSet::new(),
            pending_removal: None,
            last_result: None,
        };
        let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let header = gtk::HeaderBar::new();
        let title = gtk::Label::new(Some("Native Docker Desktop"));
        title.add_css_class("title-3");
        header.set_title_widget(Some(&title));
        let refresh = gtk::Button::with_label("Refresh");
        refresh.set_tooltip_text(Some("Refresh Docker inventory"));
        let refresh_sender = sender.input_sender().clone();
        refresh.connect_clicked(move |_| {
            let _ = refresh_sender.send(AppMsg::Refresh);
        });
        header.pack_end(&refresh);
        outer.append(&header);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
        content.set_margin_all(18);
        let connection = gtk::Label::new(None);
        connection.set_xalign(0.0);
        connection.set_wrap(true);
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some(
            "Search projects, services, containers, images, or IDs",
        ));
        search.set_hexpand(true);
        let result = gtk::Label::new(None);
        result.set_xalign(0.0);
        result.set_wrap(true);
        let confirmation = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_vexpand(true);
        scroll.set_hexpand(true);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        let workloads = gtk::Box::new(gtk::Orientation::Vertical, 10);
        scroll.set_child(Some(&workloads));
        content.append(&connection);
        content.append(&search);
        content.append(&result);
        content.append(&confirmation);
        content.append(&scroll);
        outer.append(&content);
        root.set_content(Some(&outer));

        let input_sender = sender.input_sender().clone();
        search.connect_search_changed(move |entry| {
            let _ = input_sender.send(AppMsg::SearchChanged(entry.text().to_string()));
        });
        let mut widgets = AppWidgets {
            connection,
            result,
            confirmation,
            scroll,
            workloads,
        };
        <Self as SimpleComponent>::update_view(&model, &mut widgets, sender);
        ComponentParts { model, widgets }
    }

    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        match message {
            AppMsg::Refresh => {
                let sync = self.sync.clone();
                self.runtime.spawn(async move { sync.refresh().await });
            }
            AppMsg::StoreChanged(view) => {
                self.view = *view;
                self.reconcile_selection();
            }
            AppMsg::SearchChanged(query) => self.query = query,
            AppMsg::SetProjectExpanded(project, expanded) => {
                if expanded {
                    self.expanded_projects.insert(project);
                } else {
                    self.expanded_projects.remove(&project);
                }
            }
            AppMsg::SelectContainer(id) => self.selected_container = Some(id),
            AppMsg::RequestAction(request) if request.action == ActionKind::Remove => {
                self.pending_removal = request.targets.first().cloned();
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
            AppMsg::ActionCompleted(request, result) => {
                for target in &request.targets {
                    self.in_flight.remove(&target.container_id);
                }
                self.last_result = Some(result);
            }
        }
    }

    fn update_view(&self, widgets: &mut Self::Widgets, sender: ComponentSender<Self>) {
        widgets
            .connection
            .set_label(&connection_text(&self.view.connection));
        widgets
            .result
            .set_label(&result_text(self.last_result.as_ref()));
        render_confirmation(
            &widgets.confirmation,
            self.pending_removal.as_ref(),
            &sender,
        );
        let scroll_position = widgets.scroll.vadjustment().value();
        render_workloads(
            &widgets.workloads,
            &workload_tree(&self.view, &self.query),
            &self.expanded_projects,
            &self.in_flight,
            self.selected_container.as_ref(),
            &sender,
        );
        widgets.scroll.vadjustment().set_value(scroll_position);
    }
}

impl App {
    fn run_action(&mut self, request: ActionRequest, sender: &ComponentSender<Self>) {
        if request.targets.is_empty() {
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
        self.runtime.spawn(async move {
            let result = sync.perform(request.clone()).await;
            let _ = input_sender.send(AppMsg::ActionCompleted(request, result));
        });
    }

    fn reconcile_selection(&mut self) {
        if let Some(selected) = &self.selected_container {
            if !self
                .view
                .snapshot
                .containers
                .values
                .iter()
                .any(|container| &container.id == selected)
            {
                self.selected_container = None;
            }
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
}

impl Drop for App {
    fn drop(&mut self) {
        self.sync.cancel();
    }
}

fn workload_tree(view: &InventoryView, query: &str) -> WorkloadTree {
    let connected = matches!(view.connection, ConnectionState::Connected(_));
    let tree = classify_workloads(
        &view.snapshot.containers.values,
        actions_available(view.snapshot.containers.freshness, connected),
    );
    filter_workloads(&tree, query)
}

fn render_confirmation(
    box_: &gtk::Box,
    target: Option<&ContainerTarget>,
    sender: &ComponentSender<App>,
) {
    clear_box(box_);
    let Some(target) = target else {
        return;
    };
    box_.add_css_class("card");
    let prompt = gtk::Label::new(Some(&format!(
        "Remove {} ({})? This removes only this stopped container; volumes are preserved.",
        target.display_name,
        target.container_id.display_short()
    )));
    prompt.set_xalign(0.0);
    prompt.set_hexpand(true);
    prompt.set_wrap(true);
    let cancel = gtk::Button::with_label("Cancel");
    let confirm = gtk::Button::with_label("Remove container");
    confirm.add_css_class("destructive-action");
    let cancel_sender = sender.input_sender().clone();
    cancel.connect_clicked(move |_| {
        let _ = cancel_sender.send(AppMsg::CancelRemoval);
    });
    let confirm_sender = sender.input_sender().clone();
    confirm.connect_clicked(move |_| {
        let _ = confirm_sender.send(AppMsg::ConfirmRemoval);
    });
    box_.append(&prompt);
    box_.append(&cancel);
    box_.append(&confirm);
}

fn render_workloads(
    box_: &gtk::Box,
    tree: &WorkloadTree,
    expanded_projects: &BTreeSet<ComposeProjectName>,
    in_flight: &BTreeSet<ContainerId>,
    selected: Option<&ContainerId>,
    sender: &ComponentSender<App>,
) {
    clear_box(box_);
    if tree.projects.is_empty() && tree.standalone.is_empty() {
        let empty = gtk::Label::new(Some(if tree.actions_available {
            "No matching containers."
        } else {
            "Container inventory is loading or unavailable."
        }));
        empty.set_xalign(0.0);
        empty.add_css_class("dim-label");
        box_.append(&empty);
        return;
    }
    for group in &tree.projects {
        render_project(box_, group, expanded_projects, in_flight, selected, sender);
    }
    if !tree.standalone.is_empty() {
        let standalone = gtk::Label::new(Some("Standalone"));
        standalone.set_xalign(0.0);
        standalone.add_css_class("title-4");
        box_.append(&standalone);
        for member in &tree.standalone {
            render_member(box_, member, in_flight, selected, sender);
        }
    }
}

fn render_project(
    root: &gtk::Box,
    group: &ComposeProjectGroup,
    expanded_projects: &BTreeSet<ComposeProjectName>,
    in_flight: &BTreeSet<ContainerId>,
    selected: Option<&ContainerId>,
    sender: &ComponentSender<App>,
) {
    let expander = gtk::Expander::new(None);
    expander.set_label(Some(&format!(
        "{} · {} containers · {}",
        group.key.as_str(),
        group.members.len(),
        group.state.display()
    )));
    expander.set_expanded(expanded_projects.contains(&group.key));
    expander.set_hexpand(true);
    let key = group.key.clone();
    let expanded_sender = sender.input_sender().clone();
    expander.connect_expanded_notify(move |widget| {
        let _ = expanded_sender.send(AppMsg::SetProjectExpanded(
            key.clone(),
            widget.is_expanded(),
        ));
    });
    let children = gtk::Box::new(gtk::Orientation::Vertical, 6);
    children.set_margin_start(18);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let start = action_button("Start stopped", "Start eligible project containers");
    let stop = action_button("Stop active", "Stop active project containers");
    let start_targets = targets_for_ids(group, &group.eligibility.start_targets);
    let stop_targets = targets_for_ids(group, &group.eligibility.stop_targets);
    start.set_sensitive(!start_targets.is_empty() && !has_in_flight(&start_targets, in_flight));
    stop.set_sensitive(!stop_targets.is_empty() && !has_in_flight(&stop_targets, in_flight));
    let start_sender = sender.input_sender().clone();
    start.connect_clicked(move |_| {
        let _ = start_sender.send(AppMsg::RequestAction(ActionRequest::new(
            ActionKind::Start,
            start_targets.clone(),
        )));
    });
    let stop_sender = sender.input_sender().clone();
    stop.connect_clicked(move |_| {
        let _ = stop_sender.send(AppMsg::RequestAction(ActionRequest::new(
            ActionKind::Stop,
            stop_targets.clone(),
        )));
    });
    actions.append(&start);
    actions.append(&stop);
    children.append(&actions);
    for member in &group.members {
        render_member(&children, member, in_flight, selected, sender);
    }
    expander.set_child(Some(&children));
    root.append(&expander);
}

fn render_member(
    root: &gtk::Box,
    member: &ContainerWorkload,
    in_flight: &BTreeSet<ContainerId>,
    selected: Option<&ContainerId>,
    sender: &ComponentSender<App>,
) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.add_css_class("card");
    row.set_margin_start(4);
    row.set_margin_end(4);
    row.set_margin_top(2);
    row.set_margin_bottom(2);
    let name = display_name(member);
    let select = gtk::Button::with_label(&container_row_text(member, name));
    select.set_hexpand(true);
    select.set_halign(gtk::Align::Fill);
    select.set_tooltip_text(member.container.image_reference.as_deref());
    if selected.is_some_and(|id| id == &member.container.id) {
        select.add_css_class("suggested-action");
    }
    let select_sender = sender.input_sender().clone();
    let id = member.container.id.clone();
    select.connect_clicked(move |_| {
        let _ = select_sender.send(AppMsg::SelectContainer(id.clone()));
    });
    row.append(&select);
    let busy = in_flight.contains(&member.container.id);
    let start = action_button("Start", "Start this existing container");
    start.set_sensitive(member.eligibility.can_start && !busy);
    let target = target_for(member);
    let start_sender = sender.input_sender().clone();
    start.connect_clicked(move |_| {
        let _ = start_sender.send(AppMsg::RequestAction(ActionRequest::new(
            ActionKind::Start,
            vec![target.clone()],
        )));
    });
    let stop = action_button("Stop", "Stop this existing container");
    stop.set_sensitive(member.eligibility.can_stop && !busy);
    let target = target_for(member);
    let stop_sender = sender.input_sender().clone();
    stop.connect_clicked(move |_| {
        let _ = stop_sender.send(AppMsg::RequestAction(ActionRequest::new(
            ActionKind::Stop,
            vec![target.clone()],
        )));
    });
    let remove = action_button("Remove", "Remove this stopped container after confirmation");
    remove.add_css_class("destructive-action");
    remove.set_sensitive(member.eligibility.can_remove && !busy);
    let target = target_for(member);
    let remove_sender = sender.input_sender().clone();
    remove.connect_clicked(move |_| {
        let _ = remove_sender.send(AppMsg::RequestAction(ActionRequest::new(
            ActionKind::Remove,
            vec![target.clone()],
        )));
    });
    row.append(&start);
    row.append(&stop);
    row.append(&remove);
    root.append(&row);
}

fn action_button(label: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    button.set_tooltip_text(Some(tooltip));
    button
}

fn target_for(member: &ContainerWorkload) -> ContainerTarget {
    ContainerTarget {
        container_id: member.container.id.clone(),
        display_name: display_name(member).to_owned(),
    }
}

fn targets_for_ids(group: &ComposeProjectGroup, ids: &[ContainerId]) -> Vec<ContainerTarget> {
    ids.iter()
        .filter_map(|id| {
            group
                .members
                .iter()
                .find(|member| &member.container.id == id)
        })
        .map(target_for)
        .collect()
}

fn has_in_flight(targets: &[ContainerTarget], in_flight: &BTreeSet<ContainerId>) -> bool {
    targets
        .iter()
        .any(|target| in_flight.contains(&target.container_id))
}

fn display_name(member: &ContainerWorkload) -> &str {
    member
        .container
        .names
        .first()
        .map_or(member.container.id.as_str(), String::as_str)
}

fn container_row_text(member: &ContainerWorkload, name: &str) -> String {
    let image = member
        .container
        .image_reference
        .as_deref()
        .unwrap_or("Unknown image");
    let health = member
        .container
        .health
        .as_deref()
        .unwrap_or("health unknown");
    let ports = if member.container.ports.is_empty() {
        "no published ports".to_owned()
    } else {
        member
            .container
            .ports
            .iter()
            .map(|port| match port.public_port {
                Some(public) => format!("{public}:{}", port.private_port),
                None => port.private_port.to_string(),
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "{} · {} · {} · {} · {} · {} · {}",
        member.service.as_str(),
        name,
        member.container.state_text(),
        image,
        health,
        ports,
        member.container.id.display_short()
    )
}

fn clear_box(box_: &gtk::Box) {
    while let Some(child) = box_.first_child() {
        box_.remove(&child);
    }
}

fn connection_text(connection: &ConnectionState) -> String {
    match connection {
        ConnectionState::Connecting => "Connecting to local Docker Engine…".to_owned(),
        ConnectionState::Connected(info) => format!(
            "Connected to Docker {} (API {}) at {}",
            info.engine_version, info.api_version, info.endpoint_display
        ),
        ConnectionState::Reconnecting { attempt, .. } => {
            format!("Docker connection interrupted; reconnecting (attempt {attempt})…")
        }
        ConnectionState::Disconnected(error) => error.safe_message.to_string(),
    }
}

fn result_text(result: Option<&BatchActionResult>) -> String {
    let Some(result) = result else {
        return String::new();
    };
    let headline = match result.overall {
        BatchOverall::Success => "Docker action completed.",
        BatchOverall::CompletedWithErrors => "Docker action completed with errors.",
        BatchOverall::Cancelled => "Docker action was cancelled.",
    };
    let details = result
        .targets
        .iter()
        .map(|target| match &target.error {
            Some(error) => format!(
                "{}: {} ({})",
                target.display_name,
                target.outcome_text(),
                error
            ),
            None => format!("{}: {}", target.display_name, target.outcome_text()),
        })
        .collect::<Vec<_>>()
        .join("; ");
    format!("{headline} {details}")
}

trait ContainerStateText {
    fn state_text(&self) -> &'static str;
}

impl ContainerStateText for crate::domain::ContainerSummary {
    fn state_text(&self) -> &'static str {
        match self.state {
            crate::domain::ContainerState::Created => "Created",
            crate::domain::ContainerState::Running => "Running",
            crate::domain::ContainerState::Paused => "Paused",
            crate::domain::ContainerState::Restarting => "Restarting",
            crate::domain::ContainerState::Removing => "Removing",
            crate::domain::ContainerState::Exited => "Exited",
            crate::domain::ContainerState::Dead => "Dead",
            crate::domain::ContainerState::Unknown(_) => "Unknown",
        }
    }
}

trait OutcomeText {
    fn outcome_text(&self) -> &'static str;
}

impl OutcomeText for crate::domain::TargetActionResult {
    fn outcome_text(&self) -> &'static str {
        match self.outcome {
            crate::domain::ActionOutcome::Succeeded => "succeeded",
            crate::domain::ActionOutcome::Skipped => "skipped",
            crate::domain::ActionOutcome::Failed => "failed",
            crate::domain::ActionOutcome::Cancelled => "cancelled",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::result_text;
    use crate::domain::{
        ActionKind, ActionOutcome, BatchActionResult, BatchOverall, ContainerId, TargetActionResult,
    };
    use std::time::SystemTime;

    #[test]
    fn action_result_never_hides_partial_failure() {
        let now = SystemTime::now();
        let result = BatchActionResult {
            requested_at: now,
            completed_at: now,
            targets: vec![TargetActionResult {
                container_id: ContainerId::new("example").expect("test ID"),
                display_name: "example".to_owned(),
                action: ActionKind::Start,
                outcome: ActionOutcome::Failed,
                error: None,
            }],
            overall: BatchOverall::CompletedWithErrors,
        };
        assert!(result_text(Some(&result)).contains("with errors"));
    }
}
