use super::{
    App, AppMsg, InspectionState, InspectionTab, filter_text, format_labels, format_mounts,
    format_networks, format_ports,
    log_console::LogConsole,
    row_actions::RowActions,
    stats_view::StatsView,
    style::icon,
    workload_view::{self, ContainerActions},
};
use crate::domain::{ContainerDetails, ContainerWorkload};
use relm4::{ComponentSender, gtk, gtk::prelude::*};
use std::{cell::Cell, rc::Rc};

struct Header {
    name: gtk::Label,
    state: gtk::Label,
    image: gtk::Label,
    bindings: gtk::Label,
    actions: ContainerActions,
    last: Option<(ContainerWorkload, bool)>,
}

impl Header {
    fn new(root: &gtk::Box, sender: &ComponentSender<App>) -> Self {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        row.add_css_class("inspection-heading");
        let cube =
            gtk::Image::from_icon_name(icon("wr-container-symbolic", "package-x-generic-symbolic"));
        cube.set_pixel_size(34);
        cube.add_css_class("container-cube");
        row.append(&cube);
        let name = header_label();
        name.add_css_class("containers-page-title");
        row.append(&name);
        let state = gtk::Label::new(None);
        state.add_css_class("inspection-state");
        state.set_valign(gtk::Align::Center);
        row.append(&state);
        let target = "selected container";
        let actions = ContainerActions::new(RowActions::new(target), target, sender);
        actions.controls.root.set_hexpand(true);
        actions.controls.root.set_halign(gtk::Align::End);
        row.append(&actions.controls.root);
        root.append(&row);

        let metadata = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        metadata.append(&gtk::Image::from_icon_name(icon(
            "wr-image-symbolic",
            "drive-harddisk-symbolic",
        )));
        let image = header_label();
        image.set_selectable(true);
        metadata.append(&image);
        metadata.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        metadata.append(&gtk::Image::from_icon_name("insert-link-symbolic"));
        let bindings = header_label();
        bindings.set_selectable(true);
        metadata.append(&bindings);
        root.append(&metadata);
        Self {
            name,
            state,
            image,
            bindings,
            actions,
            last: None,
        }
    }

    fn update(&mut self, member: &ContainerWorkload, busy: bool) {
        if self
            .last
            .as_ref()
            .is_some_and(|(last, pending)| last == member && *pending == busy)
        {
            return;
        }
        let container = &member.container;
        self.name.set_label(member.display_name());
        self.name.set_tooltip_text(Some(&format!(
            "{}\n{}",
            member.display_name(),
            container.id
        )));
        self.state
            .set_label(&format!("●  {}", workload_view::status_text(member)));
        self.state
            .set_tooltip_text(Some(&workload_view::format_status(member)));
        workload_view::set_status_class(&self.state, workload_view::container_status_class(member));
        self.image.set_label(
            container
                .image_reference
                .as_deref()
                .unwrap_or("Unknown image"),
        );
        self.image.set_tooltip_text(Some(&self.image.text()));
        let ports = container
            .ports
            .iter()
            .filter_map(|binding| {
                binding
                    .public_port
                    .map(|host| format!("{host}:{}", binding.private_port))
            })
            .collect::<Vec<_>>();
        self.bindings.set_label(
            if ports.is_empty() {
                "No published ports".into()
            } else {
                ports.join(",  ")
            }
            .as_str(),
        );
        self.bindings
            .set_tooltip_text(Some(&format_ports(&container.ports)));
        let command = self.actions.update(member, busy);
        if !busy {
            let button = &self.actions.controls.primary;
            let content = relm4::adw::ButtonContent::new();
            content.set_label(command);
            if let Some(icon) = button.icon_name() {
                content.set_icon_name(&icon);
            }
            button.set_child(Some(&content));
        }
        self.last = Some((member.clone(), busy));
    }
}

fn header_label() -> gtk::Label {
    let label = gtk::Label::new(None);
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label
}

pub(super) struct InspectionView {
    files: super::container_files::Files,
    terminal: super::terminal::Terminal,
    root: gtk::Box,
    page_generation: Rc<Cell<Option<u64>>>,
    header: Header,
    overview_scroll: gtk::ScrolledWindow,
    stats: StatsView,
    updating: Rc<Cell<bool>>,
    status: gtk::Label,
    stack: gtk::Stack,
    overview_stack: gtk::Stack,
    overview_values: Vec<gtk::Label>,
    environment: gtk::Label,
    reveal_buttons: [gtk::ToggleButton; 2],
    copy_inspect: gtk::Button,
    logs: LogConsole,
    inspect_search: gtk::SearchEntry,
    inspect_buffer: gtk::TextBuffer,
    inspect_scroll: gtk::ScrolledWindow,
    rendered_inspect: String,
}

impl InspectionView {
    #[allow(clippy::too_many_lines)]
    pub(super) fn new(sender: &ComponentSender<App>) -> Self {
        let updating = Rc::new(Cell::new(false));
        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        root.set_margin_start(4);
        root.set_margin_end(4);

        let header = Header::new(&root, sender);
        let status = gtk::Label::new(None);
        status.set_xalign(0.0);
        status.set_wrap(true);
        status.add_css_class("error");
        root.append(&status);

        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        let switcher = gtk::StackSwitcher::new();
        switcher.set_stack(Some(&stack));
        switcher.remove_css_class("linked");
        let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tabs.add_css_class("page-tabs");
        tabs.append(&switcher);
        root.append(&tabs);

        let overview_stack = gtk::Stack::new();
        let overview_loading =
            gtk::Label::new(Some("Loading configuration and runtime information…"));
        overview_loading.set_xalign(0.0);
        overview_loading.add_css_class("dim-label");
        overview_stack.add_named(&overview_loading, Some("loading"));
        let overview = gtk::Grid::new();
        overview.set_column_spacing(12);
        overview.set_row_spacing(12);
        overview.set_column_homogeneous(true);
        let page_generation = Rc::new(Cell::new(None));
        let reveal_buttons = ["Reveal values", "Reveal environment"].map(|title| {
            let button = gtk::ToggleButton::with_label(title);
            button.add_css_class("page-refresh");
            let input = sender.input_sender().clone();
            let updating = updating.clone();
            let generation = page_generation.clone();
            button.connect_toggled(move |button| {
                if !updating.get() {
                    if let Some(page) = generation.get() {
                        let _ =
                            input.send(AppMsg::SetEnvironmentRevealed(page, button.is_active()));
                    }
                }
            });
            button
        });

        let mut overview_values = Vec::new();
        let identity = card("Identity", None);
        add_fields(
            &identity,
            &[
                "Name",
                "Container ID",
                "Image",
                "Created",
                "Started",
                "Finished",
            ],
            &mut overview_values,
        );
        let runtime = card("Runtime", None);
        add_fields(
            &runtime,
            &[
                "State",
                "Health",
                "Restarts",
                "Restart policy",
                "Exit code",
                "Error",
            ],
            &mut overview_values,
        );
        let config = card("Configuration", None);
        add_fields(
            &config,
            &["Command", "Entrypoint", "Working directory", "User"],
            &mut overview_values,
        );
        let connections = card("Connections", None);
        add_fields(
            &connections,
            &["Ports", "Networks", "Mounts"],
            &mut overview_values,
        );
        let labels = card("Labels", None);
        let label_values = value_label();
        labels.append(&label_values);
        overview_values.push(label_values);
        let env = card("Environment", Some(&reveal_buttons[0]));
        let environment = value_label();
        env.append(&environment);
        let cards = [identity, runtime, config, connections, labels, env];
        for (row, card) in (0_i32..).zip(&cards) {
            overview.attach(card, 0, row, 1, 1);
        }
        overview_stack.add_named(&overview, Some("content"));
        let overview_scroll = gtk::ScrolledWindow::new();
        overview_scroll.set_hscrollbar_policy(gtk::PolicyType::External);
        overview_scroll.set_child(Some(&overview_stack));
        let wide = Cell::new(false);
        overview_scroll
            .hadjustment()
            .connect_changed(move |adjustment| {
                let next = adjustment.page_size() >= 860.0;
                if wide.replace(next) == next {
                    return;
                }
                // Defer until GTK finishes the allocation that changed the viewport.
                let overview = overview.clone();
                let cards = cards.clone();
                gtk::glib::idle_add_local_once(move || {
                    let columns = if next { 2 } else { 1 };
                    let layout = overview.layout_manager().expect("Grid layout");
                    for (index, card) in (0_i32..).zip(&cards) {
                        let child = layout
                            .layout_child(card)
                            .downcast::<gtk::GridLayoutChild>()
                            .expect("Grid child");
                        child.set_column(index % columns);
                        child.set_row(index / columns);
                    }
                });
            });
        stack.add_titled(&overview_scroll, Some("overview"), "Overview");

        let logs = LogConsole::new();
        let follow_sender = sender.input_sender().clone();
        let follow_updating = updating.clone();
        logs.follow.connect_active_notify(move |button| {
            if !follow_updating.get() {
                let _ = follow_sender.send(AppMsg::SetLogFollow(button.is_active()));
            }
        });
        let clear_sender = sender.input_sender().clone();
        logs.clear.connect_clicked(move |_| {
            let _ = clear_sender.send(AppMsg::ClearInspectionLogs);
        });
        let logs_search_sender = sender.input_sender().clone();
        let logs_search_updating = updating.clone();
        logs.search.connect_changed(move |entry| {
            if !logs_search_updating.get() {
                let _ = logs_search_sender.send(AppMsg::SetInspectionQuery(
                    InspectionTab::Logs,
                    entry.text().to_string(),
                ));
            }
        });
        stack.add_titled(&logs.root, Some("logs"), "Logs");

        let metrics = StatsView::new();
        stack.add_titled(&metrics.root, Some("stats"), "Stats");

        let inspect = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let inspect_search = gtk::SearchEntry::new();
        inspect_search.set_placeholder_text(Some("Filter JSON"));
        inspect_search.update_property(&[gtk::accessible::Property::Label("Filter JSON")]);
        let inspect_search_sender = sender.input_sender().clone();
        let inspect_search_updating = updating.clone();
        inspect_search.connect_changed(move |entry| {
            if !inspect_search_updating.get() {
                let _ = inspect_search_sender.send(AppMsg::SetInspectionQuery(
                    InspectionTab::Inspect,
                    entry.text().to_string(),
                ));
            }
        });
        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        inspect_search.add_css_class("page-search");
        inspect_search.set_hexpand(true);
        inspect_search.set_max_width_chars(12);
        toolbar.append(&inspect_search);
        toolbar.append(&reveal_buttons[1]);
        let copy_inspect = gtk::Button::with_label("Copy JSON");
        copy_inspect.add_css_class("page-refresh");
        let copy_sender = sender.input_sender().clone();
        let copy_page = page_generation.clone();
        copy_inspect.connect_clicked(move |_| {
            if let Some(page) = copy_page.get() {
                let _ = copy_sender.send(AppMsg::CopyInspect(page));
            }
        });
        toolbar.append(&copy_inspect);
        inspect.append(&toolbar);
        let inspect_view = gtk::TextView::new();
        inspect_view.set_editable(false);
        inspect_view.update_property(&[gtk::accessible::Property::Label(
            "Container inspection JSON",
        )]);
        inspect_view.set_cursor_visible(false);
        inspect_view.set_monospace(true);
        inspect_view.set_left_margin(16);
        inspect_view.set_right_margin(16);
        inspect_view.set_top_margin(12);
        inspect_view.set_bottom_margin(12);
        inspect_view.set_pixels_below_lines(3);
        let inspect_buffer = inspect_view.buffer();
        let inspect_scroll = gtk::ScrolledWindow::new();
        inspect_scroll.add_css_class("workload-table");
        inspect_scroll.set_overflow(gtk::Overflow::Hidden);
        inspect_scroll.set_vexpand(true);
        inspect_scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        inspect_scroll.set_child(Some(&inspect_view));
        inspect.append(&inspect_scroll);
        stack.add_titled(&inspect, Some("inspect"), "Inspect");

        let terminal = super::terminal::Terminal::new(&stack);
        let files = super::container_files::Files::new(&stack);
        let tab_sender = sender.input_sender().clone();
        let tab_updating = updating.clone();
        stack.connect_visible_child_name_notify(move |stack| {
            if !tab_updating.get() {
                if let Some(tab) =
                    InspectionTab::from_stack_name(stack.visible_child_name().as_deref())
                {
                    let _ = tab_sender.send(AppMsg::SetInspectionTab(tab));
                }
            }
        });
        root.append(&stack);

        Self {
            root,
            page_generation,
            header,
            overview_scroll,
            stats: metrics,
            files,
            terminal,
            updating,
            status,
            stack,
            overview_stack,
            overview_values,
            environment,
            reveal_buttons,
            copy_inspect,
            logs,
            inspect_search,
            inspect_buffer,
            inspect_scroll,
            rendered_inspect: String::new(),
        }
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    pub(super) fn update(
        &mut self,
        app: &App,
        inspection: &InspectionState,
        member: &ContainerWorkload,
        busy: bool,
        connected: bool,
    ) {
        let selection_changed = self.page_generation.get() != Some(inspection.page_generation);
        if selection_changed {
            self.clear_sensitive_content();
            self.page_generation.set(Some(inspection.page_generation));
            self.logs.export.set_source(format!(
                "Container {} · {}",
                member.display_name(),
                inspection.selection.container_id.display_short()
            ));
            for scroll in [
                &self.overview_scroll,
                &self.stats.root,
                &self.inspect_scroll,
            ] {
                scroll.vadjustment().set_value(0.0);
                scroll.hadjustment().set_value(0.0);
            }
        }
        self.updating.set(true);
        self.header.update(member, busy);
        self.files.update(app, inspection);
        self.terminal.update(app, inspection, busy);
        self.status.set_visible(inspection.error.is_some());
        self.status
            .set_label(inspection.error.as_deref().unwrap_or_default());
        self.stack
            .set_visible_child_name(inspection.active_tab.stack_name());
        self.update_overview(inspection);
        self.update_logs(inspection, connected);
        self.stats.update(inspection, connected);
        self.update_inspect(inspection, selection_changed);
        self.updating.set(false);
    }

    pub(super) fn clear_sensitive_content(&mut self) {
        self.updating.set(true);
        self.page_generation.set(None);
        self.files.clear();
        self.terminal.clear();
        self.logs.reset();
        self.environment.set_label("");
        self.inspect_buffer.set_text("");
        self.rendered_inspect.clear();
        self.inspect_search.set_text("");
        for button in &self.reveal_buttons {
            button.set_active(false);
        }
        self.updating.set(false);
    }

    fn update_overview(&self, inspection: &InspectionState) {
        let revealed = inspection.reveal_environment;
        let has_env = inspection
            .details
            .as_ref()
            .is_some_and(|details| !details.environment.is_empty());
        for (button, noun) in self.reveal_buttons.iter().zip(["values", "environment"]) {
            button.set_visible(has_env);
            button.set_active(revealed);
            button.set_label(&format!(
                "{} {noun}",
                if revealed { "Hide" } else { "Reveal" }
            ));
        }
        self.copy_inspect
            .set_sensitive(inspection.details.is_some());
        self.copy_inspect.set_tooltip_text(Some(if revealed {
            "Copy full JSON including environment values"
        } else {
            "Copy full JSON with environment values hidden"
        }));
        let Some(details) = inspection.details.as_ref() else {
            self.overview_stack.set_visible_child_name("loading");
            return;
        };
        self.overview_stack.set_visible_child_name("content");
        for (label, value) in self.overview_values.iter().zip(overview_values(details)) {
            if label.text() != value {
                label.set_label(&value);
                if label.has_css_class("inspection-health") {
                    workload_view::set_status_class(
                        label,
                        match value.as_str() {
                            "unhealthy" => "status-unhealthy",
                            "healthy" => "status-running",
                            "starting" => "status-transitioning",
                            _ => "status-unavailable",
                        },
                    );
                }
            }
        }
        let environment = environment_text(inspection, details);
        if self.environment.text() != environment {
            self.environment.set_label(&environment);
        }
        self.environment.set_selectable(revealed);
    }

    fn update_logs(&mut self, inspection: &InspectionState, connected: bool) {
        let failed = inspection.logs_error.as_deref();
        let live =
            connected && inspection.follow_logs && !inspection.logs_ended && failed.is_none();
        let status = match (failed, inspection.follow_logs, inspection.logs_ended) {
            _ if !connected => "Connection lost · Output may be incomplete".into(),
            (Some(message), _, _) => format!("Incomplete logs · {message}"),
            (None, true, true) => "Live stream ended · Output may be incomplete".into(),
            (None, true, false) => "Following".into(),
            (None, false, true) => "End of history".into(),
            (None, false, false) => "Loading history…".into(),
        };
        self.logs
            .follow
            .set_sensitive(connected && inspection.running);
        self.logs.follow.set_active(live);
        set_search_text(&self.logs.search, &inspection.logs_query);
        self.logs.render(
            &inspection.logs,
            inspection.selection.generation,
            &inspection.logs_query,
            |_| None,
        );
        self.logs.status(
            &status,
            !connected || failed.is_some() || (inspection.follow_logs && !live),
            &inspection.logs,
        );
    }

    fn update_inspect(&mut self, inspection: &InspectionState, selection_changed: bool) {
        set_search_text(&self.inspect_search, &inspection.inspect_query);
        let text = inspection.details.as_ref().map_or_else(
            || "Loading raw inspect JSON…".to_owned(),
            |details| {
                filter_text(
                    details.inspect_json(inspection.reveal_environment),
                    &inspection.inspect_query,
                )
            },
        );
        if text != self.rendered_inspect {
            let position = self.inspect_scroll.vadjustment().value();
            self.inspect_buffer.set_text(&text);
            self.rendered_inspect = text;
            if !selection_changed {
                // GtkTextView revalidates the buffer asynchronously. Restoring
                // before that layout pass loses the viewport when the old
                // first visible paragraph is deleted.
                let adjustment = self.inspect_scroll.vadjustment();
                gtk::glib::idle_add_local_once(move || adjustment.set_value(position));
            }
        }
    }
}

fn card(title: &str, action: Option<&gtk::ToggleButton>) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("workload-table");
    card.add_css_class("inspection-card");
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let name = gtk::Label::new(Some(title));
    name.set_hexpand(true);
    name.set_xalign(0.0);
    name.add_css_class("title-3");
    heading.append(&name);
    if let Some(action) = action {
        heading.append(action);
    }
    card.append(&heading);
    card
}

fn add_fields(card: &gtk::Box, names: &[&str], values: &mut Vec<gtk::Label>) {
    let grid = gtk::Grid::new();
    grid.set_column_spacing(16);
    for (name, row) in names.iter().zip(0_i32..) {
        let key = gtk::Label::new(Some(name));
        key.add_css_class("inspection-key");
        key.set_xalign(0.0);
        key.set_yalign(0.0);
        key.set_width_chars(13);
        let value = value_label();
        if *name == "Health" {
            value.add_css_class("inspection-health");
        }
        grid.attach(&key, 0, row * 2, 1, 1);
        grid.attach(&value, 1, row * 2, 1, 1);
        if row > 0 {
            grid.attach(
                &gtk::Separator::new(gtk::Orientation::Horizontal),
                0,
                row * 2 - 1,
                2,
                1,
            );
        }
        values.push(value);
    }
    card.append(&grid);
}

fn value_label() -> gtk::Label {
    let value = gtk::Label::new(None);
    value.set_xalign(0.0);
    value.set_yalign(0.0);
    value.set_wrap(true);
    value.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    value.set_hexpand(true);
    value.set_selectable(true);
    value
}

fn set_search_text(search: &gtk::SearchEntry, value: &str) {
    if search.text().as_str() != value {
        search.set_text(value);
    }
}

fn overview_values(details: &ContainerDetails) -> Vec<String> {
    let text = |value: &Option<String>| {
        value
            .as_deref()
            .filter(|value| !value.is_empty())
            .unwrap_or("Unavailable")
            .to_owned()
    };
    let timestamp = |value: &Option<String>| {
        if value
            .as_deref()
            .is_some_and(|date| date.starts_with("0001-01-01T00:00:00"))
        {
            "Unavailable".to_owned()
        } else {
            text(value)
        }
    };
    let number = |value: Option<i64>| {
        value.map_or_else(|| "Unavailable".to_owned(), |value| value.to_string())
    };
    let state = &details.state;
    vec![
        text(&details.name),
        details.id.to_string(),
        text(&details.image),
        timestamp(&details.created_at),
        timestamp(&state.started_at),
        timestamp(&state.finished_at),
        text(&state.status),
        text(&state.health),
        number(state.restart_count),
        text(&details.restart_policy),
        number(state.exit_code),
        text(&state.error),
        text(&details.command),
        if details.entrypoint.is_empty() {
            "Unavailable".to_owned()
        } else {
            details.entrypoint.join(" ")
        },
        text(&details.working_dir),
        text(&details.user),
        format_ports(&details.ports),
        format_networks(details),
        format_mounts(details),
        format_labels(&details.labels),
    ]
}

fn environment_text(inspection: &InspectionState, details: &ContainerDetails) -> String {
    let values = if inspection.reveal_environment {
        details
            .environment
            .iter()
            .map(|entry| {
                entry.value.as_ref().map_or_else(
                    || entry.name.clone(),
                    |value| format!("{}={value}", entry.name),
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        details
            .environment
            .iter()
            .map(crate::domain::EnvironmentEntry::concealed)
            .collect::<Vec<_>>()
            .join("\n")
    };
    if values.is_empty() {
        "No environment entries.".to_owned()
    } else {
        values
    }
}
