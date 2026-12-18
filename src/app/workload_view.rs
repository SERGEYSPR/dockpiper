use super::bulk::Check;
use super::row_actions::RowActions;
use super::style::icon;
use super::{App, AppMsg};
use crate::domain::{
    ActionKind, ActionRequest, ComposeProjectGroup, ComposeProjectName, ContainerId,
    ContainerState, ContainerTarget, ContainerWorkload, ResourceFreshness, WorkloadMode,
    WorkloadProjection, WorkloadRow, WorkloadTree,
};
use relm4::ComponentSender;
use relm4::gtk::{self, pango, prelude::*};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

const STATUS_CLASSES: &[&str] = &[
    "status-running",
    "status-stopped",
    "status-mixed",
    "status-transitioning",
    "status-unhealthy",
    "status-unavailable",
];

// Every grid gets the same horizontal size groups AND the same expansion
// policy. Size groups alone do not distribute surplus space between columns.
struct ColumnLayout {
    groups: [gtk::SizeGroup; 5],
    width: Cell<f64>,
}

impl ColumnLayout {
    fn new() -> Self {
        Self {
            groups: std::array::from_fn(|_| gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal)),
            width: Cell::new(0.0),
        }
    }

    fn visible(column: usize, width: f64) -> bool {
        match column {
            2 => width >= 600.0,
            3 => width >= 760.0,
            _ => true,
        }
    }

    fn resize(&self, width: f64) {
        let old = self.width.replace(width);
        for (index, group) in self.groups.iter().enumerate() {
            if Self::visible(index, old) != Self::visible(index, width) {
                for widget in group.widgets() {
                    widget.set_visible(Self::visible(index, width));
                }
            }
        }
    }

    fn attach(&self, grid: &gtk::Grid, cells: [&gtk::Widget; 5]) {
        for (index, (group, cell)) in self.groups.iter().zip(cells).enumerate() {
            cell.set_vexpand(true);
            cell.set_hexpand(matches!(index, 0 | 2 | 3));
            cell.set_visible(Self::visible(index, self.width.get()));
            group.add_widget(cell);
            grid.attach(cell, i32::try_from(index).unwrap(), 0, 1, 1);
        }
    }
}

#[derive(PartialEq, Eq)]
pub(super) enum WorkloadSelection {
    Project(ComposeProjectName),
    Container(ContainerId),
}

pub(super) struct WorkloadView {
    scroll: gtk::ScrolledWindow,
    root: gtk::Box,
    rows: gtk::Box,
    empty: gtk::Label,
    standalone: gtk::Box,
    footer: gtk::Label,
    columns: Rc<ColumnLayout>,
    pending_focus: Option<(gtk::Widget, usize)>,
    all: Option<Check>,
    project_rows: BTreeMap<ComposeProjectName, ProjectRow>,
    container_rows: BTreeMap<ContainerId, ContainerRow>,
}

impl WorkloadView {
    pub(super) fn new(scroll: &gtk::ScrolledWindow, sender: &ComponentSender<App>) -> Self {
        Self::build(scroll, "Name", Some(Check::new(None, sender)))
    }

    pub(super) fn table(scroll: &gtk::ScrolledWindow, heading: &str) -> Self {
        Self::build(scroll, heading, None)
    }

    fn build(scroll: &gtk::ScrolledWindow, heading: &str, all: Option<Check>) -> Self {
        let columns = Rc::new(ColumnLayout::new());
        let root = gtk::Box::new(gtk::Orientation::Vertical, 16);
        let table = gtk::Box::new(gtk::Orientation::Vertical, 0);
        table.add_css_class("workload-table");
        table.add_css_class("containers-table");
        table.set_overflow(gtk::Overflow::Hidden);
        table.set_accessible_role(gtk::AccessibleRole::Grid);
        root.append(&table);
        let header = table_grid("workload-header");
        let labels = [
            heading,
            "Status / CPU · Memory",
            "Image",
            "Ports",
            "Actions",
        ]
        .map(|text| {
            let label = cell_label(text, "heading");
            label.set_accessible_role(gtk::AccessibleRole::ColumnHeader);
            label
        });
        let identity = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        if let Some(check) = &all {
            identity.append(&check.widget);
        } else {
            labels[0].set_margin_start(28);
        }
        identity.append(&labels[0]);
        let mut cells = labels.each_ref().map(Cast::upcast_ref);
        cells[0] = identity.upcast_ref();
        columns.attach(&header, cells);
        table.append(&header);
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
        rows.set_accessible_role(gtk::AccessibleRole::RowGroup);
        table.append(&rows);
        let footer = gtk::Label::new(None);
        footer.add_css_class("workload-footer");
        footer.set_xalign(0.0);
        footer.set_wrap(true);
        footer.set_vexpand(true);
        footer.set_valign(gtk::Align::End);
        root.append(&footer);

        let empty = gtk::Label::new(None);
        empty.set_xalign(0.0);
        empty.set_wrap(true);
        empty.set_margin_start(24);
        empty.set_margin_end(24);
        empty.set_margin_top(24);
        empty.set_margin_bottom(24);
        empty.add_css_class("dim-label");
        rows.append(&empty);
        let standalone = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        standalone.add_css_class("standalone-row");
        standalone.append(&folder_icon());
        standalone.append(&cell_label("Standalone", "workload-primary"));
        rows.append(&standalone);

        let responsive_columns = columns.clone();
        let responsive_table = table.downgrade();
        scroll.hadjustment().connect_changed(move |adjustment| {
            let width = adjustment.page_size();
            responsive_columns.resize(width);
            if let Some(table) = responsive_table.upgrade() {
                set_class(&table, "spacious", width >= 1150.0);
            }
        });

        Self {
            scroll: scroll.clone(),
            root,
            rows,
            empty,
            standalone,
            footer,
            columns,
            all,
            pending_focus: None,
            project_rows: BTreeMap::new(),
            container_rows: BTreeMap::new(),
        }
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn update(
        &mut self,
        complete: &WorkloadTree,
        visible: &WorkloadProjection<'_>,
        freshness: ResourceFreshness,
        mode: WorkloadMode,
        expanded_projects: &BTreeSet<ComposeProjectName>,
        in_flight: &BTreeSet<ContainerId>,
        selection: &crate::domain::BulkSelection,
        can_delete_projects: bool,
        project_preparing: &BTreeSet<ComposeProjectName>,
        project_deleting: &BTreeSet<ComposeProjectName>,
        sender: &ComponentSender<App>,
    ) -> Vec<(WorkloadSelection, gtk::Button)> {
        let focus = self.row_focus();
        self.reconcile_rows(complete, sender);
        let (count, eligible) = selection.counts();
        if let Some(all) = &self.all {
            all.update(
                "Select all visible eligible containers",
                count > 0 && count == eligible,
                eligible > 0,
                count > 0 && count != eligible,
            );
        }
        self.footer.set_label(&footer_text(visible, freshness));

        let ordered = visible.rows(mode, expanded_projects);
        let mut projects = BTreeSet::new();
        let mut containers = BTreeSet::new();
        let mut standalone_visible = false;
        let mut previous: Option<gtk::Widget> = None;
        let mut buttons = Vec::new();
        for entry in ordered {
            let widget: &gtk::Widget = match entry {
                WorkloadRow::Project {
                    group,
                    matching,
                    expanded,
                } => {
                    projects.insert(&group.key);
                    buttons.push((
                        WorkloadSelection::Project(group.key.clone()),
                        self.project_rows[&group.key].name_button.clone(),
                    ));
                    let row = &self.project_rows[&group.key];
                    row.update(
                        group,
                        in_flight,
                        ProjectPresentationState {
                            expanded,
                            matching,
                            search_revealed: visible.searching,
                            can_delete: can_delete_projects,
                            preparing: project_preparing.contains(&group.key),
                            deleting: project_deleting.contains(&group.key),
                        },
                    );
                    row.root.upcast_ref()
                }
                WorkloadRow::Standalone { matching } => {
                    standalone_visible = true;
                    self.standalone
                        .set_tooltip_text(Some(&format!("{matching} matching containers")));
                    self.standalone.upcast_ref()
                }
                WorkloadRow::Container {
                    member,
                    project_child,
                } => {
                    let id = &member.container.id;
                    containers.insert(id);
                    let row = &self.container_rows[id];
                    row.update_check(member, selection);
                    row.update(
                        member,
                        project_child,
                        mode == WorkloadMode::Grouped,
                        in_flight,
                    );
                    buttons.push((
                        WorkloadSelection::Container(id.clone()),
                        row.name_button.clone(),
                    ));
                    row.root.upcast_ref()
                }
            };
            widget.set_visible(true);
            self.rows.reorder_child_after(widget, previous.as_ref());
            previous = Some(widget.clone());
        }
        self.standalone.set_visible(standalone_visible);
        for (key, row) in &self.project_rows {
            row.root.set_visible(projects.contains(key));
        }
        for (id, row) in &self.container_rows {
            row.root.set_visible(containers.contains(id));
        }

        let is_empty = visible.projects.is_empty() && visible.standalone.is_empty();
        self.empty.set_visible(is_empty);
        if is_empty {
            self.empty.set_label(&super::feedback::empty_message(
                freshness,
                visible.filtered && visible.inventory.total > 0,
                "containers",
            ));
            self.rows
                .reorder_child_after(&self.empty, gtk::Widget::NONE);
        }
        if let Some((widget, index)) = focus {
            self.restore_row_focus(widget, index, freshness);
        }
        buttons
    }

    fn visible_names(&self) -> impl Iterator<Item = gtk::Widget> {
        std::iter::successors(self.rows.first_child(), WidgetExt::next_sibling)
            .filter_map(|row| row.downcast::<gtk::Grid>().ok()?.child_at(0, 0))
            .map(|cell| {
                cell.downcast_ref::<gtk::Box>()
                    .and_then(WidgetExt::last_child)
                    .unwrap_or(cell)
            })
            .filter(WidgetExt::is_visible)
    }

    fn row_focus(&mut self) -> Option<(gtk::Widget, usize)> {
        let pending = self.pending_focus.take();
        let Some(focus) = self.rows.root()?.focus() else {
            return pending;
        };
        let row = self.rows.focus_child()?;
        let index = self
            .visible_names()
            .position(|item| item.is_ancestor(&row))?;
        Some((focus, index))
    }

    fn restore_row_focus(
        &mut self,
        widget: gtk::Widget,
        index: usize,
        freshness: ResourceFreshness,
    ) {
        if self.rows.root().and_then(|root| root.focus()).is_some() {
            return;
        }
        // GTK clears focus when refresh temporarily disables a lifecycle action.
        // Retain that exact widget only until the response or another focus change.
        if widget.is_ancestor(&self.rows) && widget.is_mapped() {
            if freshness == ResourceFreshness::Refreshing {
                self.pending_focus = Some((widget, index));
                return;
            }
            if widget.is_sensitive() && widget.grab_focus() {
                return;
            }
        }
        // Never transfer a pending command to another target's lifecycle button.
        if let Some(name) = self
            .visible_names()
            .skip(index)
            .find(WidgetExt::is_sensitive)
            .or_else(|| self.visible_names().filter(WidgetExt::is_sensitive).last())
        {
            name.grab_focus();
        }
    }

    fn reconcile_rows(&mut self, tree: &WorkloadTree, sender: &ComponentSender<App>) {
        let project_keys = tree
            .projects
            .iter()
            .map(|group| group.key.clone())
            .collect::<BTreeSet<_>>();
        let container_ids = tree
            .projects
            .iter()
            .flat_map(|group| group.members.iter())
            .chain(tree.standalone.iter())
            .map(|member| member.container.id.clone())
            .collect::<BTreeSet<_>>();

        let removed_projects = self
            .project_rows
            .keys()
            .filter(|key| !project_keys.contains(*key))
            .cloned()
            .collect::<Vec<_>>();
        for key in removed_projects {
            if let Some(row) = self.project_rows.remove(&key) {
                self.rows.remove(&row.root);
            }
        }

        for key in project_keys {
            self.project_rows.entry(key.clone()).or_insert_with(|| {
                let row = ProjectRow::new(key, sender, &self.columns);
                self.rows.append(&row.root);
                row
            });
        }
        self.reconcile_containers(container_ids, sender);
    }

    pub(super) fn update_services(
        &mut self,
        group: &ComposeProjectGroup,
        app: &App,
        sender: &ComponentSender<App>,
        returning: bool,
    ) {
        let focus = self.row_focus();
        self.reconcile_containers(
            group
                .members
                .iter()
                .map(|member| member.container.id.clone())
                .collect(),
            sender,
        );
        self.empty.set_visible(false);
        self.standalone.set_visible(false);
        self.footer.set_visible(false);
        let mut previous: Option<&gtk::Grid> = None;
        for member in &group.members {
            let id = &member.container.id;
            let row = &self.container_rows[id];
            row.update(member, false, false, &app.in_flight);
            row.service.set_visible(true);
            row.service.add_css_class("heading");
            row.name.set_max_width_chars(40);
            row.name.set_ellipsize(pango::EllipsizeMode::Middle);
            row.name.remove_css_class("workload-primary");
            row.name.add_css_class("workload-secondary");
            row.name.set_hexpand(true);
            let one_off = member
                .container
                .labels
                .get("com.docker.compose.oneoff")
                .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
            let title = format!(
                "{}{}",
                member.service.as_str(),
                if one_off { " · One-off" } else { "" }
            );
            row.service.set_label(&title);
            let detail = format!("{} · {}", member.display_name(), id.display_short());
            row.name.set_label(&detail);
            row.name_button
                .update_property(&[gtk::accessible::Property::Label(&format!(
                    "Inspect {title} · {detail}"
                ))]);
            row.name_button
                .set_tooltip_text(Some(&format!("{title}\n{}\n{id}", member.display_name())));
            self.rows.reorder_child_after(&row.root, previous);
            previous = Some(&row.root);
            if returning && app.containers.selected.as_ref() == Some(id) {
                row.name_button.grab_focus();
            }
        }
        if let Some((widget, index)) = focus {
            self.restore_row_focus(widget, index, app.view.snapshot.containers.freshness);
        }
    }

    fn reconcile_containers(
        &mut self,
        container_ids: BTreeSet<ContainerId>,
        sender: &ComponentSender<App>,
    ) {
        let removed_containers = self
            .container_rows
            .keys()
            .filter(|id| !container_ids.contains(*id))
            .cloned()
            .collect::<Vec<_>>();
        for id in removed_containers {
            if let Some(row) = self.container_rows.remove(&id) {
                self.rows.remove(&row.root);
            }
        }

        for id in container_ids {
            self.container_rows.entry(id.clone()).or_insert_with(|| {
                let check = self
                    .all
                    .as_ref()
                    .map(|_| Check::new(Some(id.clone()), sender));
                let row = ContainerRow::new(id, sender, &self.columns, check);
                self.rows.append(&row.root);
                row
            });
        }
    }
}

struct ProjectRow {
    root: gtk::Grid,
    name_button: gtk::Button,
    name: gtk::Label,
    summary: gtk::Label,
    chevron: gtk::Image,
    status: gtk::Label,
    disclosure: gtk::Button,
    expanded: Rc<Cell<bool>>,
    actions: ProjectActions,
}

pub(super) struct ProjectActions {
    pub(super) controls: RowActions,
    stop: gtk::Button,
    restart: RestartButton,
    delete: gtk::Button,
    primary_request: Rc<RefCell<Option<ActionRequest>>>,
    stop_request: Rc<RefCell<Option<ActionRequest>>>,
}

#[derive(Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
struct ProjectPresentationState {
    expanded: bool,
    matching: usize,
    search_revealed: bool,
    can_delete: bool,
    preparing: bool,
    deleting: bool,
}

impl ProjectRow {
    fn new(
        project: ComposeProjectName,
        sender: &ComponentSender<App>,
        columns: &ColumnLayout,
    ) -> Self {
        let root = table_grid("workload-row");
        root.add_css_class("project-row");
        let name_button = gtk::Button::new();
        name_button.set_has_frame(false);
        name_button.set_halign(gtk::Align::Fill);
        name_button.set_hexpand(true);
        name_button.add_css_class("workload-name-button");
        let name_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let chevron = gtk::Image::from_icon_name(icon("wr-expand-symbolic", "pan-end-symbolic"));
        let name = cell_label("", "workload-primary");
        let summary = cell_label("", "workload-secondary");
        let disclosure = gtk::Button::new();
        disclosure.set_has_frame(false);
        disclosure.add_css_class("workload-name-button");
        disclosure.set_child(Some(&chevron));
        let identity = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        identity.append(&disclosure);
        identity.append(&name_button);
        name_box.append(&folder_icon());
        name_box.append(&name);
        name_box.append(&summary);
        name_button.set_child(Some(&name_box));
        let status = cell_label("", "workload-status");
        let actions = ProjectActions::new(project.clone(), sender);
        let input = sender.input_sender().clone();
        let tooltip = format!("Open Compose project {}", project.as_str());
        name_button.set_tooltip_text(Some(&tooltip));
        name_button.update_property(&[gtk::accessible::Property::Label(&tooltip)]);
        let key = project.clone();
        name_button.connect_clicked(move |_| {
            let _ = input.send(AppMsg::SelectProject(key.clone()));
        });
        columns.attach(
            &root,
            [
                identity.upcast_ref(),
                status.upcast_ref(),
                cell_label("", "workload-image").upcast_ref(),
                cell_label("", "workload-ports").upcast_ref(),
                actions.controls.root.upcast_ref(),
            ],
        );

        let expanded = Rc::new(Cell::new(false));
        let remembered = expanded.clone();
        let input = sender.input_sender().clone();
        let expansion_project = project;
        disclosure.connect_clicked(move |_| {
            let _ = input.send(AppMsg::SetProjectExpanded(
                expansion_project.clone(),
                !remembered.get(),
            ));
        });

        Self {
            root,
            name_button,
            name,
            summary,
            chevron,
            status,
            disclosure,
            expanded,
            actions,
        }
    }

    fn update(
        &self,
        group: &ComposeProjectGroup,
        in_flight: &BTreeSet<ContainerId>,
        presentation: ProjectPresentationState,
    ) {
        self.name.set_label(group.key.as_str());
        let total = group.members.len();
        self.summary.set_visible(presentation.matching < total);
        self.summary
            .set_label(&format!("{} of {total}", presentation.matching));
        let running = format!("{}/{} running", group.running_count, total);
        let state = if group.unhealthy_count > 0 {
            format!("{} unhealthy", group.unhealthy_count)
        } else {
            group.state.display().to_owned()
        };
        let summary = if group.unhealthy_count > 0
            || matches!(
                group.state,
                crate::domain::GroupState::Transitioning | crate::domain::GroupState::Unavailable
            ) {
            &state
        } else {
            &running
        };
        self.status.set_label(summary);
        self.status
            .set_tooltip_text(Some(&format!("{state} · {running}")));
        self.update_disclosure(group, presentation);
        set_status_class(&self.status, project_status_class(group));
        self.actions.update(
            group,
            in_flight,
            presentation.preparing || presentation.deleting,
            presentation.can_delete,
            presentation.matching < total,
        );
    }

    fn update_disclosure(
        &self,
        group: &ComposeProjectGroup,
        presentation: ProjectPresentationState,
    ) {
        self.expanded.set(presentation.expanded);
        self.disclosure.set_sensitive(!presentation.search_revealed);
        self.disclosure
            .set_tooltip_text(Some(if presentation.search_revealed {
                "Search reveals matches. Clear search to toggle this project."
            } else {
                group.key.as_str()
            }));
        let visibly_expanded = presentation.expanded;
        self.chevron.set_icon_name(Some(if visibly_expanded {
            icon("wr-collapse-symbolic", "pan-down-symbolic")
        } else {
            icon("wr-expand-symbolic", "pan-end-symbolic")
        }));
        let action = if visibly_expanded {
            "Collapse"
        } else {
            "Expand"
        };
        self.disclosure.update_property(&[
            gtk::accessible::Property::Label(&format!(
                "{action} Compose project {}",
                group.key.as_str()
            )),
            gtk::accessible::Property::Level(1),
        ]);
        self.disclosure
            .update_state(&[gtk::accessible::State::Expanded(Some(visibly_expanded))]);
    }
}

pub(super) fn project_status_class(group: &ComposeProjectGroup) -> &'static str {
    if group.unhealthy_count > 0 {
        "status-unhealthy"
    } else {
        match group.state {
            crate::domain::GroupState::Running => "status-running",
            crate::domain::GroupState::Stopped => "status-stopped",
            crate::domain::GroupState::Mixed => "status-mixed",
            crate::domain::GroupState::Transitioning => "status-transitioning",
            crate::domain::GroupState::Unavailable => "status-unavailable",
        }
    }
}

impl ProjectActions {
    pub(super) fn update_labeled(&self, group: &ComposeProjectGroup, app: &App) {
        let key = &group.key;
        self.update(
            group,
            &app.in_flight,
            app.project_preparing.contains(key) || app.project_deleting.contains(key),
            app.can_delete_projects(),
            false,
        );
        if let Some(icon) = self.controls.primary.icon_name() {
            let content = relm4::adw::ButtonContent::new();
            content.set_icon_name(&icon);
            content.set_label(if group.eligibility.start_targets.is_empty() {
                "Stop"
            } else {
                "Start"
            });
            self.controls.primary.set_child(Some(&content));
        }
    }

    pub(super) fn new(project: ComposeProjectName, sender: &ComponentSender<App>) -> Self {
        let target = format!("Compose project {}", project.as_str());
        let actions = RowActions::new(&target);
        let stop = actions.item(
            stop_icon(),
            "Stop active containers",
            &format!("Stop active containers in {target}"),
        );
        let restart = RestartButton::new(&actions, &target, sender);
        let delete = actions.removal("Delete project…", &format!("Delete {target}"));
        let primary_request = bind_action(&actions.primary, sender);
        let stop_request = bind_action(&stop, sender);
        let input = sender.input_sender().clone();
        delete.connect_clicked(move |_| {
            let _ = input.send(AppMsg::RequestProjectDeletion(project.clone()));
        });

        Self {
            controls: actions,
            stop,
            restart,
            delete,
            primary_request,
            stop_request,
        }
    }
    pub(super) fn update(
        &self,
        group: &ComposeProjectGroup,
        in_flight: &BTreeSet<ContainerId>,
        pending: bool,
        can_delete: bool,
        filtered: bool,
    ) {
        let start_targets = targets_for_ids(group, &group.eligibility.start_targets);
        let stop_targets = targets_for_ids(group, &group.eligibility.stop_targets);
        let busy = pending
            || group
                .members
                .iter()
                .any(|m| in_flight.contains(&m.container.id));
        self.restart.update(
            group
                .members
                .iter()
                .filter(|m| m.can_restart())
                .map(target_for)
                .collect(),
            busy,
        );
        let mixed = !start_targets.is_empty() && !stop_targets.is_empty();
        self.stop.set_visible(mixed);
        self.stop.set_sensitive(!busy);
        let stop_count = stop_targets.len();
        let stop = ActionRequest::new(ActionKind::Stop, stop_targets);
        let (primary, secondary) = if start_targets.is_empty() {
            (stop, None)
        } else {
            (
                ActionRequest::new(ActionKind::Start, start_targets),
                mixed.then_some(stop),
            )
        };
        let count = primary.targets.len();
        let name = project_command(group, primary.action, count);
        self.controls
            .set_primary(lifecycle_icon(primary.action), &name, busy, count > 0);
        let stop_name = project_command(group, ActionKind::Stop, stop_count);
        self.stop.set_tooltip_text(Some(&stop_name));
        self.stop
            .update_property(&[gtk::accessible::Property::Label(&stop_name)]);
        *self.primary_request.borrow_mut() = Some(primary);
        *self.stop_request.borrow_mut() = secondary;
        let reason = if busy {
            Some("Wait for the current project operation to finish.")
        } else if !can_delete {
            Some("Fresh container and network inventory is required for deletion.")
        } else if group.transitioning_count > 0 {
            Some("Wait for transitioning containers before deletion.")
        } else {
            None
        };
        self.delete.set_sensitive(reason.is_none());
        self.controls.set_hint(
            group
                .eligibility
                .reason
                .or(reason)
                .or_else(|| (count == 0).then_some("No containers can start or stop."))
                .or_else(|| {
                    filtered.then_some("Actions include eligible containers hidden by filters.")
                }),
        );
    }
}

struct ContainerRow {
    check: Option<Check>,
    root: gtk::Grid,
    name_button: gtk::Button,
    name: gtk::Label,
    service: gtk::Label,
    cube: gtk::Image,
    usage: gtk::Label,
    status_dot: gtk::Label,
    image: gtk::Label,
    ports: gtk::Label,
    status: gtk::Label,
    actions: ContainerActions,
}

pub(super) struct ContainerActions {
    pub(super) controls: RowActions,
    remove: gtk::Button,
    restart: RestartButton,
    primary_request: Rc<RefCell<Option<ActionRequest>>>,
    remove_request: Rc<RefCell<Option<ActionRequest>>>,
}

impl ContainerRow {
    fn new(
        container: ContainerId,
        sender: &ComponentSender<App>,
        columns: &ColumnLayout,
        check: Option<Check>,
    ) -> Self {
        let root = table_grid("workload-row");
        root.add_css_class("container-row");
        let name_button = gtk::Button::new();
        name_button.set_has_frame(false);
        name_button.set_halign(gtk::Align::Fill);
        name_button.set_hexpand(true);
        name_button.add_css_class("workload-name-button");
        let name_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let cube =
            gtk::Image::from_icon_name(icon("wr-container-symbolic", "package-x-generic-symbolic"));
        cube.set_pixel_size(20);
        cube.add_css_class("container-cube");
        let name = cell_label("", "workload-primary");
        name_box.append(&cube);
        let names = gtk::Box::new(gtk::Orientation::Vertical, 2);
        names.set_valign(gtk::Align::Center);
        let service = cell_label("", "workload-primary");
        service.set_visible(false);
        names.append(&service);
        names.append(&name);
        name_box.append(&names);
        name_button.set_child(Some(&name_box));

        let state = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let status_dot = status_dot();
        let status = cell_label("", "workload-status");
        state.append(&status_dot);
        let lines = gtk::Box::new(gtk::Orientation::Vertical, 0);
        lines.set_valign(gtk::Align::Center);
        lines.append(&status);
        let usage = cell_label("— · —", "workload-secondary");
        usage.set_width_chars(21);
        usage.set_max_width_chars(21);
        lines.append(&usage);
        state.append(&lines);
        let image = cell_label("", "workload-image");
        let ports = cell_label("", "workload-ports");
        let target = format!("container {}", container.display_short());
        let actions = RowActions::new(&target);
        let inspect = actions.item(
            "dialog-information-symbolic",
            "Inspect",
            &format!("Inspect {target}"),
        );
        let input = sender.input_sender().clone();
        let id = container.clone();
        inspect.connect_clicked(move |_| {
            let _ = input.send(AppMsg::SelectContainer(id.clone()));
        });
        let actions = ContainerActions::new(actions, &target, sender);
        let identity = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        if let Some(check) = &check {
            identity.append(&check.widget);
        }
        identity.append(&name_button);
        columns.attach(
            &root,
            [
                identity.upcast_ref(),
                state.upcast_ref(),
                image.upcast_ref(),
                ports.upcast_ref(),
                actions.controls.root.upcast_ref(),
            ],
        );

        let input = sender.input_sender().clone();
        name_button.connect_clicked(move |_| {
            let _ = input.send(AppMsg::SelectContainer(container.clone()));
        });

        Self {
            check,
            root,
            name_button,
            name,
            service,
            cube,
            usage,
            status_dot,
            image,
            ports,
            status,
            actions,
        }
    }

    fn update_check(&self, member: &ContainerWorkload, selection: &crate::domain::BulkSelection) {
        let id = &member.container.id;
        if let Some(check) = &self.check {
            let (checked, enabled) = selection.state(id);
            check.update(
                &format!(
                    "Select container {} · {}",
                    member.display_name(),
                    id.display_short()
                ),
                checked,
                enabled,
                false,
            );
            set_class(&self.root, "selected-row", checked);
        }
    }

    fn update(
        &self,
        member: &ContainerWorkload,
        project_child: bool,
        grouped: bool,
        in_flight: &BTreeSet<ContainerId>,
    ) {
        let display_name = member.display_name();
        self.name_button.update_property(&[
            gtk::accessible::Property::Label(&format!("Inspect container {display_name}")),
            gtk::accessible::Property::Level(if project_child { 2 } else { 1 }),
        ]);
        self.cube.set_margin_start(if grouped { 6 } else { 0 });
        self.name.set_label(display_name);
        let details = if project_child {
            format!(
                "{display_name} · {}\n{}",
                member.service.as_str(),
                member.container.id.as_str()
            )
        } else {
            format!("{display_name}\n{}", member.container.id.as_str())
        };
        self.name_button.set_tooltip_text(Some(&details));
        self.name_button
            .update_property(&[gtk::accessible::Property::Description(&details)]);
        self.image.set_label(
            member
                .container
                .image_reference
                .as_deref()
                .unwrap_or("Unknown image"),
        );
        self.ports.set_label(&format_ports(member));
        self.image.set_tooltip_text(Some(&self.image.text()));
        self.ports
            .set_tooltip_text(Some(&super::format_ports(&member.container.ports)));
        self.usage
            .set_visible(member.container.state == ContainerState::Running);
        self.status.set_label(status_text(member));
        self.status.set_tooltip_text(Some(&format_status(member)));
        let status_class = container_status_class(member);
        set_status_class(&self.status_dot, status_class);
        self.actions
            .update(member, in_flight.contains(&member.container.id));
    }
}

impl ContainerActions {
    pub(super) fn new(actions: RowActions, target: &str, sender: &ComponentSender<App>) -> Self {
        let restart = RestartButton::new(&actions, target, sender);
        let remove = actions.removal("Remove…", &format!("Remove {target}"));
        let primary_request = bind_action(&actions.primary, sender);
        let remove_request = bind_action(&remove, sender);
        Self {
            controls: actions,
            remove,
            restart,
            primary_request,
            remove_request,
        }
    }

    pub(super) fn update(&self, member: &ContainerWorkload, busy: bool) -> &'static str {
        let display_name = member.display_name();
        let target = target_for(member);
        let eligible = &member.eligibility;
        let (action, command) = if matches!(
            member.container.state,
            ContainerState::Running | ContainerState::Paused
        ) {
            (ActionKind::Stop, "Stop")
        } else {
            (ActionKind::Start, "Start")
        };
        self.controls.set_primary(
            lifecycle_icon(action),
            &format!(
                "{command} container {display_name} ({})",
                member.container.id.display_short()
            ),
            busy,
            eligible.can_start || eligible.can_stop,
        );
        *self.primary_request.borrow_mut() = Some(ActionRequest::new(action, vec![target.clone()]));
        self.restart.update(
            member
                .can_restart()
                .then(|| target.clone())
                .into_iter()
                .collect(),
            busy,
        );
        *self.remove_request.borrow_mut() =
            Some(ActionRequest::new(ActionKind::Remove, vec![target]));
        self.remove.set_sensitive(eligible.can_remove && !busy);
        self.controls.set_hint(if busy {
            Some("Container operation in progress.")
        } else if !eligible.can_remove {
            Some(
                eligible
                    .reason
                    .unwrap_or("Stop this container before removing it."),
            )
        } else if !eligible.can_start {
            Some("A dead container can only be removed.")
        } else {
            None
        });
        command
    }
}

struct RestartButton {
    button: gtk::Button,
    request: Rc<RefCell<Option<ActionRequest>>>,
}

impl RestartButton {
    fn new(actions: &RowActions, target: &str, sender: &ComponentSender<App>) -> Self {
        let button = actions.item(
            "view-refresh-symbolic",
            "Restart…",
            &format!("Restart {target}"),
        );
        let request = bind_action(&button, sender);
        Self { button, request }
    }

    fn update(&self, targets: Vec<ContainerTarget>, busy: bool) {
        self.button.set_sensitive(!busy && !targets.is_empty());
        self.button.set_visible(!targets.is_empty());
        *self.request.borrow_mut() =
            (!targets.is_empty()).then_some(ActionRequest::new(ActionKind::Restart, targets));
    }
}

fn project_command(group: &ComposeProjectGroup, action: ActionKind, count: usize) -> String {
    let verb = if action == ActionKind::Start {
        "Start"
    } else {
        "Stop"
    };
    let noun = if count == 1 {
        "container"
    } else {
        "containers"
    };
    format!(
        "{verb} {count} eligible {noun} in the entire {} project",
        group.key.as_str()
    )
}

fn stop_icon() -> &'static str {
    icon("wr-stop-symbolic", "media-playback-stop-symbolic")
}

fn lifecycle_icon(action: ActionKind) -> &'static str {
    if action == ActionKind::Start {
        icon("wr-start-symbolic", "media-playback-start-symbolic")
    } else {
        stop_icon()
    }
}

fn bind_action(
    button: &gtk::Button,
    sender: &ComponentSender<App>,
) -> Rc<RefCell<Option<ActionRequest>>> {
    let binding = Rc::new(RefCell::new(None::<ActionRequest>));
    let request = binding.clone();
    let input = sender.input_sender().clone();
    button.connect_clicked(move |_| {
        if let Some(request) = request.borrow().clone() {
            let _ = input.send(AppMsg::RequestAction(request));
        }
    });
    binding
}

fn table_grid(class: &str) -> gtk::Grid {
    let grid = gtk::Grid::new();
    grid.set_accessible_role(gtk::AccessibleRole::Row);
    grid.set_column_spacing(16);
    grid.set_vexpand(false);
    grid.add_css_class(class);
    grid.set_hexpand(true);
    grid
}

fn folder_icon() -> gtk::Image {
    let folder = gtk::Image::from_icon_name(icon("wr-project-symbolic", "folder-symbolic"));
    folder.set_pixel_size(21);
    folder
}

fn cell_label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.add_css_class(class);
    match class {
        "workload-primary" => label.set_max_width_chars(24),
        "workload-image" => label.set_max_width_chars(26),
        "workload-ports" => label.set_max_width_chars(20),
        "workload-status" => label.set_width_chars(14),
        _ => {}
    }
    label
}

fn footer_text(visible: &WorkloadProjection<'_>, freshness: ResourceFreshness) -> String {
    let counts = visible.matching;
    let total = visible.inventory.total;
    let prefix = match freshness {
        ResourceFreshness::Loading => return "Loading containers…".into(),
        ResourceFreshness::Unavailable => return "Container counts unavailable".into(),
        ResourceFreshness::Stale if total == 0 => return "Container counts unavailable".into(),
        ResourceFreshness::Stale => "Last known · ",
        _ => "",
    };
    let number = if visible.filtered {
        format!("{} of {total}", counts.total)
    } else {
        total.to_string()
    };
    let noun = if total == 1 {
        "container"
    } else {
        "containers"
    };
    format!(
        "{prefix}{number} {noun}  ·  {} running  ·  {} stopped",
        counts.running, counts.stopped
    )
}

fn status_dot() -> gtk::Label {
    let dot = gtk::Label::new(Some("●"));
    dot.add_css_class("workload-status-dot");
    dot
}

pub(super) fn set_status_class(widget: &impl IsA<gtk::Widget>, class: &str) {
    for old in STATUS_CLASSES {
        widget.remove_css_class(old);
    }
    widget.add_css_class(class);
}

fn set_class(widget: &impl IsA<gtk::Widget>, class: &str, enabled: bool) {
    if enabled {
        widget.add_css_class(class);
    } else {
        widget.remove_css_class(class);
    }
}

fn target_for(member: &ContainerWorkload) -> ContainerTarget {
    ContainerTarget {
        container_id: member.container.id.clone(),
        display_name: member.display_name().to_owned(),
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

fn format_ports(member: &ContainerWorkload) -> String {
    if member.container.ports.is_empty() {
        return "—".to_owned();
    }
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
}

pub(super) fn format_status(member: &ContainerWorkload) -> String {
    let base = member
        .container
        .status
        .clone()
        .unwrap_or_else(|| state_text(&member.container.state).to_owned());
    member
        .container
        .health
        .as_ref()
        .map_or(base.clone(), |health| {
            if base
                .to_ascii_lowercase()
                .contains(&health.to_ascii_lowercase())
            {
                base
            } else {
                format!("{base} · {health}")
            }
        })
}

pub(super) fn container_status_class(member: &ContainerWorkload) -> &'static str {
    if member
        .container
        .health
        .as_deref()
        .is_some_and(|health| health.eq_ignore_ascii_case("unhealthy"))
    {
        return "status-unhealthy";
    }
    match member.container.state {
        ContainerState::Running | ContainerState::Paused => "status-running",
        ContainerState::Created | ContainerState::Exited | ContainerState::Dead => "status-stopped",
        ContainerState::Restarting | ContainerState::Removing => "status-transitioning",
        ContainerState::Unknown(_) => "status-unavailable",
    }
}

pub(super) fn status_text(member: &ContainerWorkload) -> &'static str {
    if member
        .container
        .health
        .as_deref()
        .is_some_and(|h| h.eq_ignore_ascii_case("unhealthy"))
    {
        "Unhealthy"
    } else {
        state_text(&member.container.state)
    }
}

pub(super) fn state_text(state: &ContainerState) -> &'static str {
    match state {
        ContainerState::Created => "Created",
        ContainerState::Running => "Running",
        ContainerState::Paused => "Paused",
        ContainerState::Restarting => "Restarting",
        ContainerState::Removing => "Removing",
        ContainerState::Exited => "Stopped",
        ContainerState::Dead => "Dead",
        ContainerState::Unknown(_) => "Unknown",
    }
}

// Refresh only these labels. Routing every sample through the inventory update
// would reconcile and refocus the entire table while someone is navigating.
pub(super) struct RowMonitor(Rc<RefCell<Option<Viewport>>>);

struct Viewport {
    scroll: gtk::ScrolledWindow,
    generation: crate::domain::ConnectionGeneration,
    stats: crate::sync::RowStats,
    rows: Vec<(ContainerId, gtk::Grid, gtk::Label)>,
}

impl RowMonitor {
    pub(super) fn new(containers: &WorkloadView, services: &WorkloadView) -> Self {
        use gtk::glib;
        let monitor = Self(Rc::default());
        for table in [containers, services] {
            let weak = Rc::downgrade(&monitor.0);
            table.scroll.vadjustment().connect_value_changed(move |_| {
                if let Some(state) = weak.upgrade() {
                    if let Some(viewport) = &*state.borrow() {
                        viewport.refresh();
                    }
                }
            });
        }
        let weak = Rc::downgrade(&monitor.0);
        glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
            let Some(state) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if let Some(viewport) = &*state.borrow() {
                viewport.refresh();
            }
            glib::ControlFlow::Continue
        });
        monitor
    }

    pub(super) fn update(&self, app: &App, table: Option<&WorkloadView>) {
        let generation = app.view.snapshot.generation;
        let stats = &app.sync.row_stats;
        let current = matches!(
            app.view.connection,
            crate::domain::ConnectionState::Connected(_)
        ) && matches!(
            app.view.snapshot.containers.freshness,
            ResourceFreshness::Fresh | ResourceFreshness::Refreshing
        );
        let mut active = self.0.borrow_mut();
        *active = None;
        if let Some(table) = table {
            let mut rows = Vec::new();
            for (id, row) in &table.container_rows {
                if !row.root.get_visible() || !row.usage.get_visible() {
                    continue;
                }
                if current {
                    rows.push((id.clone(), row.root.clone(), row.usage.clone()));
                } else {
                    row.usage.set_label("— · —");
                    row.usage.set_tooltip_text(Some(
                        "CPU and memory unavailable · inventory out of date",
                    ));
                }
            }
            if !rows.is_empty() {
                let viewport = Viewport {
                    scroll: table.scroll.clone(),
                    generation,
                    stats: stats.clone(),
                    rows,
                };
                viewport.refresh();
                *active = Some(viewport);
                return;
            }
        }
        stats.show(generation, BTreeSet::new());
    }
}

impl Viewport {
    fn refresh(&self) {
        let mut ids = BTreeSet::new();
        for (id, row, label) in &self.rows {
            let visible = row.is_mapped()
                && row.compute_bounds(&self.scroll).is_some_and(|rect| {
                    rect.height() > 0.
                        && rect.y() + rect.height() > 0.
                        && f64::from(rect.y()) < f64::from(self.scroll.height())
                });
            if visible {
                ids.insert(id.clone());
            }
            let point = visible
                .then(|| self.stats.current(self.generation, id))
                .flatten();
            let text = point
                .as_ref()
                .map_or_else(|| "— · —".to_string(), super::stats_view::row_usage);
            if label.text() != text || label.tooltip_text().is_none() {
                label.set_label(&text);
                label.set_tooltip_text(Some(&format!(
                    "CPU · Memory\n{text}\n— means unavailable or older than 10 seconds"
                )));
            }
        }
        self.stats.show(self.generation, ids);
    }
}
