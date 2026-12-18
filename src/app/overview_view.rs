use super::{
    App, AppMsg, MainPage, complete_workload_tree,
    feedback::empty_message,
    style::icon,
    workload_view::{ProjectActions, project_status_class, set_status_class},
};
use crate::domain::{
    ComposeProjectGroup, ComposeProjectName, ConnectionState, RecentEvent, ResourceCategoryKind,
    ResourceFreshness, WorkloadStatus,
};
use relm4::{ComponentSender, gtk, gtk::prelude::*};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

type CardLink = (MainPage, &'static str, fn() -> AppMsg);

pub(super) struct OverviewView {
    pub(super) root: gtk::Box,
    dot: gtk::Label,
    engine: gtk::Label,
    cards: [CountCard; 4],
    usage: super::overview_usage::UsageCard,
    events: EventCard,
    table: gtk::Box,
    header: gtk::Box,
    columns: [gtk::SizeGroup; 5],
    title: gtk::Label,
    empty: gtk::Label,
    rows: BTreeMap<ComposeProjectName, ProjectRow>,
    origin: Option<ComposeProjectName>,
}

fn label(text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).xalign(0.).build()
}

impl OverviewView {
    pub(super) fn new(
        window: &relm4::adw::ApplicationWindow,
        sender: &ComponentSender<App>,
    ) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 24);
        root.add_css_class("overview");
        let subtitle = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let dot = label("●");
        let engine = label("");
        engine.set_wrap(true);
        engine.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        subtitle.append(&dot);
        subtitle.append(&engine);
        root.append(&subtitle);
        let counts = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        counts.set_homogeneous(true);
        let cards: [CardLink; 4] = [
            (
                MainPage::Containers,
                icon("wr-container-symbolic", "view-list-symbolic"),
                || AppMsg::ShowContainers,
            ),
            (
                MainPage::Images,
                icon("wr-image-symbolic", "image-x-generic-symbolic"),
                || AppMsg::ShowImages,
            ),
            (
                MainPage::Volumes,
                icon("wr-volume-symbolic", "drive-harddisk-symbolic"),
                || AppMsg::ShowVolumes,
            ),
            (
                MainPage::Networks,
                icon("wr-network-symbolic", "network-wired-symbolic"),
                || AppMsg::ShowNetworks,
            ),
        ];
        let cards = cards
            .map(|(page, symbol, message)| CountCard::new(&counts, page, symbol, message, sender));
        root.append(&counts);
        let summary = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        summary.set_homogeneous(true);
        let usage = super::overview_usage::UsageCard::new(&summary, sender);
        let events = EventCard::new(&summary);
        root.append(&summary);
        let projects = gtk::Box::new(gtk::Orientation::Vertical, 16);
        projects.add_css_class("image-details-card");
        let title = label("Compose projects");
        title.add_css_class("title-2");
        projects.append(&title);
        let table = gtk::Box::new(gtk::Orientation::Vertical, 0);
        table.add_css_class("workload-table");
        table.set_overflow(gtk::Overflow::Hidden);
        let columns = std::array::from_fn(|_| gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal));
        let header = project_line(
            &columns,
            &label("Project"),
            &label("Status"),
            &label("Services"),
            &label("Running"),
            &label(""),
        );
        header.add_css_class("workload-header");
        table.append(&header);
        projects.append(&table);
        let empty = label("");
        empty.add_css_class("dim-label");
        projects.append(&empty);
        root.append(&projects);

        let body = root.clone();
        window.connect_realize(move |window| {
            if let Some(surface) = window.surface() {
                let body = body.clone();
                surface.connect_layout(move |_, width, _| {
                    if width >= 1480 {
                        body.add_css_class("spacious");
                    } else {
                        body.remove_css_class("spacious");
                    }
                });
            }
        });
        Self {
            root,
            dot,
            engine,
            cards,
            usage,
            events,
            table,
            header,
            columns,
            title,
            empty,
            rows: BTreeMap::new(),
            origin: None,
        }
    }

    pub(super) fn remember(&mut self, key: &ComposeProjectName) {
        self.origin = Some(key.clone());
    }

    pub(super) fn update(&mut self, app: &App, sender: &ComponentSender<App>, returning: bool) {
        let (engine, class) = engine_summary(&app.view.connection, &app.view.engine_name());
        self.engine.set_label(&engine);
        set_status_class(&self.dot, class);
        self.usage.update(&app.view.disk_usage);
        self.events.update(app);
        let snapshot = &app.view.snapshot;
        let tree = complete_workload_tree(&app.view);
        let counts = tree.filter("", WorkloadStatus::All).inventory;
        let freshness = snapshot.containers.freshness;
        self.cards[0].update(freshness, counts.total, Some(counts.running));
        self.title.set_label(match freshness {
            ResourceFreshness::Stale => "Compose projects · Stale",
            ResourceFreshness::Unavailable => "Compose projects · Unavailable",
            _ => "Compose projects",
        });
        // Match inventory identity without rebuilding tags and attachment lists.
        self.cards[1].update(
            snapshot.images.freshness,
            snapshot
                .images
                .values
                .iter()
                .map(|image| &image.id)
                .collect::<BTreeSet<_>>()
                .len(),
            None,
        );
        self.cards[2].update(
            snapshot.volumes.freshness,
            snapshot
                .volumes
                .values
                .iter()
                .map(|volume| &volume.name)
                .collect::<BTreeSet<_>>()
                .len(),
            None,
        );
        self.cards[3].update(
            snapshot.networks.freshness,
            snapshot.networks.values.len(),
            None,
        );
        self.empty.set_visible(tree.projects.is_empty());
        self.empty
            .set_label(&empty_message(freshness, false, "Compose projects"));
        self.table.set_visible(!tree.projects.is_empty());
        let keys = tree
            .projects
            .iter()
            .map(|g| &g.key)
            .collect::<BTreeSet<_>>();
        self.rows.retain(|key, row| {
            let present = keys.contains(key);
            if !present {
                self.table.remove(&row.root);
            }
            present
        });
        let mut previous = self.header.clone();
        for group in &tree.projects {
            let row = self.rows.entry(group.key.clone()).or_insert_with(|| {
                let row = ProjectRow::new(&group.key, &self.columns, sender);
                self.table.insert_child_after(&row.root, Some(&previous));
                row
            });
            row.update(group, app);
            previous = row.root.clone();
        }
        if returning {
            if let Some(row) = self
                .origin
                .take()
                .and_then(|key| self.rows.get(&key))
                .or_else(|| tree.projects.first().and_then(|g| self.rows.get(&g.key)))
            {
                row.link.grab_focus();
            } else {
                self.cards[0].button.grab_focus();
            }
        }
    }
}

fn engine_summary(connection: &ConnectionState, name: &str) -> (String, &'static str) {
    match connection {
        ConnectionState::Connecting => (format!("{name}  ·  Connecting…"), "status-transitioning"),
        ConnectionState::Reconnecting { .. } => {
            (format!("{name}  ·  Reconnecting…"), "status-transitioning")
        }
        ConnectionState::Disconnected(_) => {
            (format!("{name}  ·  Disconnected"), "status-unhealthy")
        }
        ConnectionState::Connected(info) => {
            let mut fields = vec![name.to_owned()];
            if !matches!(info.engine_version.as_str(), "" | "unknown") {
                fields.push(format!("Docker {}", info.engine_version));
            }
            let platform = [
                info.operating_system.as_deref(),
                info.architecture.as_deref(),
            ]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("/");
            if !platform.is_empty() {
                fields.push(platform);
            }
            (fields.join("  ·  "), "status-running")
        }
    }
}

struct EventCard {
    title: gtk::Label,
    empty: gtk::Label,
    rows: Rc<[EventRow; 4]>,
}

impl EventCard {
    fn new(parent: &gtk::Box) -> Self {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("image-details-card");
        let title = label("Recent events");
        title.add_css_class("title-2");
        title.set_margin_bottom(10);
        card.append(&title);
        let empty = label("");
        empty.add_css_class("dim-label");
        empty.set_wrap(true);
        card.append(&empty);
        let rows = Rc::new(std::array::from_fn(|_| EventRow::new(&card)));
        parent.append(&card);

        // Update visible ages without querying Docker or rebuilding Overview.
        let weak = Rc::downgrade(&rows);
        gtk::glib::timeout_add_seconds_local(15, move || {
            let Some(rows) = weak.upgrade() else {
                return gtk::glib::ControlFlow::Break;
            };
            for row in rows.iter().filter(|row| row.root.is_mapped()) {
                row.update_age();
            }
            gtk::glib::ControlFlow::Continue
        });
        Self { title, empty, rows }
    }

    fn update(&self, app: &App) {
        let mut events = app.view.recent_events.latest();
        let live = matches!(app.view.connection, ConnectionState::Connected(_));
        self.title.set_label(if !live && events.len() > 0 {
            "Recent events · Stale"
        } else {
            "Recent events"
        });
        self.empty.set_visible(events.len() == 0);
        self.empty.set_label(if live {
            "No events in this session yet."
        } else {
            "Engine events unavailable."
        });
        for row in self.rows.iter() {
            let event = events.next();
            row.root.set_visible(event.is_some());
            if let Some(event) = event {
                row.update(event);
            }
        }
    }
}

struct EventRow {
    root: gtk::Box,
    dot: gtk::Label,
    name: gtk::Label,
    action: gtk::Label,
    age: gtk::Label,
    timestamp: Cell<i64>,
}

impl EventRow {
    fn new(parent: &gtk::Box) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        root.add_css_class("overview-event");
        let dot = label("●");
        let name = label("");
        name.add_css_class("heading");
        name.set_hexpand(true);
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let action = label("");
        action.set_width_chars(12);
        let age = label("");
        age.set_width_chars(12);
        age.set_xalign(1.);
        for item in [&dot, &name, &action, &age] {
            root.append(item);
        }
        parent.append(&root);
        Self {
            root,
            dot,
            name,
            action,
            age,
            timestamp: Cell::new(0),
        }
    }

    fn update(&self, event: &RecentEvent) {
        self.name.set_label(&event.identity);
        let kind = match event.category {
            ResourceCategoryKind::Containers => "Container",
            ResourceCategoryKind::Networks => "Network",
            ResourceCategoryKind::Images => "Image",
            ResourceCategoryKind::Volumes => "Volume",
        };
        self.name
            .set_tooltip_text(Some(&format!("{kind} · {}", event.identity)));
        self.action.set_label(event.action);
        set_status_class(
            &self.dot,
            match event.action {
                "started" | "restarted" | "resumed" | "connected" => "status-running",
                "stopped" | "exited" | "killed" | "removed" => "status-unhealthy",
                _ => "status-unavailable",
            },
        );
        self.timestamp.set(event.timestamp_seconds);
        self.update_age();
    }

    fn update_age(&self) {
        let seconds = self.timestamp.get();
        let now = gtk::glib::real_time() / 1_000_000;
        let age = now.saturating_sub(seconds);
        let text = if seconds <= 0 {
            "Unavailable".to_owned()
        } else if !(0..86400).contains(&age) {
            gtk::glib::DateTime::from_unix_local(seconds)
                .and_then(|date| date.format("%F"))
                .map_or_else(|_| "Unavailable".to_owned(), |date| date.to_string())
        } else {
            match age {
                0..60 => "Just now".to_owned(),
                60..120 => "1 minute ago".to_owned(),
                120..3600 => format!("{} minutes ago", age / 60),
                3600..7200 => "1 hour ago".to_owned(),
                _ => format!("{} hours ago", age / 3600),
            }
        };
        self.age.set_label(&text);
    }
}

struct CountCard {
    button: gtk::Button,
    number: gtk::Label,
    detail: gtk::Label,
}

fn count_text(
    freshness: ResourceFreshness,
    total: usize,
    running: Option<usize>,
) -> (String, String) {
    let detail = match freshness {
        ResourceFreshness::Loading => return ("…".into(), "Loading".into()),
        ResourceFreshness::Unavailable => return ("—".into(), "Unavailable".into()),
        ResourceFreshness::Stale if total == 0 => return ("—".into(), "Unavailable".into()),
        ResourceFreshness::Stale => "Stale",
        ResourceFreshness::Refreshing => "Refreshing",
        ResourceFreshness::Fresh => "",
    };
    let mut details = running.map_or_else(String::new, |n| format!("({n} running)"));
    if !detail.is_empty() {
        if !details.is_empty() {
            details.push('\n');
        }
        details.push_str(detail);
    }
    (total.to_string(), details)
}

impl CountCard {
    fn new(
        parent: &gtk::Box,
        page: MainPage,
        symbol: &str,
        message: fn() -> AppMsg,
        sender: &ComponentSender<App>,
    ) -> Self {
        let button = gtk::Button::new();
        button.add_css_class("overview-count");
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        let image = gtk::Image::from_icon_name(symbol);
        image.set_pixel_size(28);
        image.set_valign(gtk::Align::Start);
        content.append(&image);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let title = label(page.title());
        title.add_css_class("heading");
        column.append(&title);
        let number = label("");
        number.add_css_class("containers-page-title");
        column.append(&number);
        let detail = label("");

        column.append(&detail);
        content.append(&column);
        button.set_child(Some(&content));
        let input = sender.input_sender().clone();
        button.connect_clicked(move |_| {
            let _ = input.send(message());
        });
        parent.append(&button);
        Self {
            button,
            number,
            detail,
        }
    }

    fn update(&self, freshness: ResourceFreshness, total: usize, running: Option<usize>) {
        let (count, note) = count_text(freshness, total, running);
        self.number.set_label(&count);
        self.detail.set_label(&note);
        set_status_class(
            &self.detail,
            match freshness {
                ResourceFreshness::Stale | ResourceFreshness::Unavailable => "status-mixed",
                _ => "status-unavailable",
            },
        );
    }
}

fn project_line(
    columns: &[gtk::SizeGroup; 5],
    name: &impl IsA<gtk::Widget>,
    status: &impl IsA<gtk::Widget>,
    services: &gtk::Label,
    running: &gtk::Label,
    actions: &impl IsA<gtk::Widget>,
) -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    name.set_hexpand(true);
    status.set_hexpand(true);
    status.set_width_request(130);
    for counter in [services, running] {
        counter.set_width_chars(9);
        counter.set_hexpand(true);
    }
    columns[0].add_widget(name);
    columns[1].add_widget(status);
    columns[2].add_widget(services);
    columns[3].add_widget(running);
    columns[4].add_widget(actions);
    line.append(name);
    line.append(status);
    line.append(services);
    line.append(running);
    line.append(actions);
    line
}

struct ProjectRow {
    root: gtk::Box,
    link: gtk::Button,
    dot: gtk::Label,
    status: gtk::Label,
    services: gtk::Label,
    running: gtk::Label,
    actions: ProjectActions,
}

impl ProjectRow {
    fn new(
        key: &ComposeProjectName,
        columns: &[gtk::SizeGroup; 5],
        sender: &ComponentSender<App>,
    ) -> Self {
        let link = gtk::Button::new();
        link.add_css_class("flat");
        link.add_css_class("workload-name-button");
        let name = label(key.as_str());
        name.add_css_class("heading");
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        name.set_max_width_chars(12);
        link.set_child(Some(&name));
        link.set_tooltip_text(Some(key.as_str()));
        let input = sender.input_sender().clone();
        let project = key.clone();
        link.connect_clicked(move |_| {
            let _ = input.send(AppMsg::SelectProject(project.clone()));
        });
        let state = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let dot = label("●");
        let status = label("");
        state.append(&dot);
        state.append(&status);
        let services = label("");
        let running = label("");
        let actions = ProjectActions::new(key.clone(), sender);
        let root = project_line(
            columns,
            &link,
            &state,
            &services,
            &running,
            &actions.controls.root,
        );
        root.add_css_class("workload-row");
        root.add_css_class("inspection-heading");
        Self {
            root,
            link,
            dot,
            status,
            services,
            running,
            actions,
        }
    }

    fn update(&self, group: &ComposeProjectGroup, app: &App) {
        set_status_class(&self.dot, project_status_class(group));
        self.status.set_label(&format!(
            "{}/{} running",
            group.running_count,
            group.members.len()
        ));
        self.status.set_tooltip_text(Some(group.state.display()));
        self.services
            .set_label(&group.service_counts.len().to_string());
        self.running.set_label(&group.running_count.to_string());
        self.actions.update_labeled(group, app);
    }
}

#[cfg(test)]
mod tests {
    use super::{ResourceFreshness, count_text};

    #[test]
    fn only_a_current_empty_inventory_reports_zero() {
        assert_eq!(count_text(ResourceFreshness::Fresh, 0, None).0, "0");
        for state in [
            ResourceFreshness::Loading,
            ResourceFreshness::Unavailable,
            ResourceFreshness::Stale,
        ] {
            let (total, detail) = count_text(state, 0, Some(0));
            assert_ne!(total, "0");
            assert!(!detail.contains("running"));
        }
    }

    #[test]
    fn stale_running_counts_are_labeled() {
        let (total, detail) = count_text(ResourceFreshness::Stale, 8, Some(6));
        assert_eq!(total, "8");
        assert!(detail.contains("6 running") && detail.contains("Stale"));
    }
}
