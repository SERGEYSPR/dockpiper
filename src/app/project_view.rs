use super::{
    App, AppMsg,
    compose_file::ComposeFileTab,
    project_log_tab::ProjectLogTab,
    style::icon,
    workload_view::{ProjectActions, WorkloadView, project_status_class, set_status_class},
};
use crate::domain::{
    ComposeProjectGroup, ComposeProjectName, ConnectionGeneration, ProjectResource,
    ResourceCategoryKind, project_resources,
};
use relm4::{ComponentSender, adw, adw::prelude::*, gtk};
use std::fmt::Write;

pub(super) struct ProjectView {
    pub(super) root: gtk::Box,
    header: gtk::Box,
    title: gtk::Label,
    running: gtk::Label,
    summary: gtk::Label,
    actions: Option<(ComposeProjectName, ProjectActions)>,
    stack: gtk::Stack,
    pub(super) logs: ProjectLogTab,
    pub(super) file: ComposeFileTab,
    networks: ResourceTab,
    volumes: ResourceTab,
    pub(super) services: WorkloadView,
    scroll: gtk::ScrolledWindow,
}

impl ProjectView {
    pub(super) fn new(sender: &ComponentSender<App>) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        root.set_margin_start(4);
        root.set_margin_end(4);
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        header.add_css_class("inspection-heading");
        let folder = gtk::Image::from_icon_name(icon("wr-project-symbolic", "folder-symbolic"));
        folder.set_pixel_size(34);
        header.append(&folder);
        let title = gtk::Label::new(None);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.add_css_class("containers-page-title");
        header.append(&title);
        let running = gtk::Label::new(None);
        running.add_css_class("inspection-state");
        running.set_valign(gtk::Align::Center);
        header.append(&running);
        root.append(&header);
        let summary = gtk::Label::new(None);
        summary.set_xalign(0.0);
        summary.set_wrap(true);
        summary.set_selectable(true);
        root.append(&summary);

        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        let switcher = gtk::StackSwitcher::new();
        switcher.set_stack(Some(&stack));
        switcher.remove_css_class("linked");
        let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tabs.add_css_class("page-tabs");
        tabs.append(&switcher);
        root.append(&tabs);
        root.append(&stack);
        let scroll = gtk::ScrolledWindow::new();
        let services = WorkloadView::table(&scroll, "Service / Container");
        scroll.set_child(Some(services.widget()));
        stack.add_titled(&scroll, Some("services"), "Services");
        let logs = ProjectLogTab::new(&stack, sender);
        let file = ComposeFileTab::new(&stack);
        let networks = ResourceTab::new(&stack, "Networks");
        let volumes = ResourceTab::new(&stack, "Volumes");
        Self {
            stack,
            logs,
            file,
            networks,
            volumes,
            root,
            header,
            title,
            running,
            summary,
            actions: None,
            services,
            scroll,
        }
    }

    pub(super) fn update(
        &mut self,
        group: &ComposeProjectGroup,
        app: &App,
        sender: &ComponentSender<App>,
        previous: Option<&str>,
    ) {
        let key = &group.key;
        if self.actions.as_ref().is_none_or(|(old, _)| old != key) {
            if let Some((_, actions)) = self.actions.take() {
                self.header.remove(&actions.controls.root);
            }
            let actions = ProjectActions::new(key.clone(), sender);
            actions.controls.root.set_hexpand(true);
            actions.controls.root.set_halign(gtk::Align::End);
            self.header.append(&actions.controls.root);
            self.actions = Some((key.clone(), actions));
        }
        let (_, actions) = self.actions.as_ref().unwrap();
        actions.update_labeled(group, app);
        self.title.set_label(key.as_str());
        self.title.set_tooltip_text(Some(key.as_str()));
        self.running.set_label(&format!(
            "{}/{} running",
            group.running_count,
            group.members.len()
        ));
        set_status_class(&self.running, project_status_class(group));
        let services = group.service_counts.len();
        let mut summary = format!(
            "{} service{}  ·  {} stopped",
            services,
            if services == 1 { "" } else { "s" },
            group.stopped_count
        );
        if group.unhealthy_count > 0 {
            let _ = write!(summary, "  ·  {} unhealthy", group.unhealthy_count);
        }
        if group.transitioning_count > 0 {
            let _ = write!(summary, "  ·  {} transitioning", group.transitioning_count);
        }
        if let Some(files) = compose_files(group) {
            let _ = write!(summary, "  ·  Project label (unverified) · {files}");
        }
        self.summary.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        self.summary.set_label(&summary);
        if matches!(previous, Some("workloads" | "overview")) {
            self.stack.set_visible_child_name("services");
            self.scroll.vadjustment().set_value(0.0);
        }
        if self.stack.visible_child_name().as_deref() == Some("logs") {
            self.logs.update(group, app);
        } else {
            self.logs.stop();
        }
        if self.stack.visible_child_name().as_deref() == Some("compose-file") {
            self.file.bind(app.view.snapshot.generation, key);
        } else {
            self.file.clear();
        }
        self.networks
            .update(key, app, sender, ResourceCategoryKind::Networks);
        self.volumes
            .update(key, app, sender, ResourceCategoryKind::Volumes);
        self.services
            .update_services(group, app, sender, previous == Some("inspection"));
    }
}

// A mixed snapshot may describe several deployments. Show the path only
// when all members report the same value. Never access a host file.
fn compose_files(group: &ComposeProjectGroup) -> Option<&str> {
    let mut labels = group.members.iter().map(|member| {
        member
            .container
            .labels
            .get("com.docker.compose.project.config_files")
    });
    let first = labels.next()??;
    (!first.trim().is_empty() && labels.all(|label| label == Some(first))).then_some(first)
}

struct ResourceTab {
    list: gtk::ListBox,
    rendered: Option<RenderedResources>,
}

#[derive(PartialEq)]
struct RenderedResources {
    generation: ConnectionGeneration,
    project: ComposeProjectName,
    current: bool,
    rows: Vec<ProjectResource>,
}

impl ResourceTab {
    fn new(stack: &gtk::Stack, title: &str) -> Self {
        let list = gtk::ListBox::new();
        list.add_css_class("boxed-list");
        list.set_selection_mode(gtk::SelectionMode::None);
        list.set_valign(gtk::Align::Start);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_child(Some(&list));
        stack.add_titled(&scroll, Some(&title.to_lowercase()), title);
        Self {
            list,
            rendered: None,
        }
    }

    fn update(
        &mut self,
        project: &ComposeProjectName,
        app: &App,
        sender: &ComponentSender<App>,
        category: ResourceCategoryKind,
    ) {
        let snapshot = &app.view.snapshot;
        let current = app.can_mutate(category);
        let rows = project_resources(snapshot, project, category);
        let key = RenderedResources {
            generation: snapshot.generation,
            project: project.clone(),
            current,
            rows,
        };
        if self.rendered.as_ref() == Some(&key) {
            return;
        }
        while let Some(row) = self.list.first_child() {
            self.list.remove(&row);
        }
        let networks = category == ResourceCategoryKind::Networks;
        if !current || key.rows.is_empty() {
            let message = if !current {
                "Waiting for current inventory. Links are unavailable."
            } else if networks {
                "No network attachments reported for this project."
            } else {
                "No named volume mounts reported for this project."
            };
            let row = adw::ActionRow::new();
            row.set_title(message);
            self.list.append(&row);
        }
        for item in &key.rows {
            let row = adw::ActionRow::new();
            let symbol = if networks {
                icon("wr-network-symbolic", "network-wired-symbolic")
            } else {
                icon("wr-volume-symbolic", "drive-harddisk-symbolic")
            };
            row.add_prefix(&gtk::Image::from_icon_name(symbol));
            row.set_use_markup(false);
            row.set_title(if item.name.trim().is_empty() {
                "Unknown name"
            } else {
                &item.name
            });
            let mut subtitle = item.members.join(", ");
            if let Some(id) = &item.network_id {
                subtitle = format!("{}  ·  {subtitle}", id.display_short());
                row.set_tooltip_text(Some(id.as_str()));
            }
            row.set_subtitle(&subtitle);
            let status = match &item.link {
                None => "Unresolved",
                Some(_) if item.compose_owned => "Compose-owned",
                Some(_) => "Preserved on project deletion",
            };
            let label = gtk::Label::new(Some(status));
            label.add_css_class("workload-secondary");
            if item.shared {
                let shared = gtk::Label::new(Some("Shared"));
                shared.add_css_class("heading");
                shared.set_margin_end(12);
                row.add_suffix(&shared);
            }
            row.add_suffix(&label);
            if let Some(link) = item.link.as_ref().filter(|_| current) {
                row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
                row.set_activatable(true);
                let input = sender.input_sender().clone();
                let project = project.clone();
                let generation = snapshot.generation;
                let link = link.clone();
                row.connect_activated(move |_| {
                    let _ = input.send(AppMsg::OpenProjectResource(
                        generation,
                        project.clone(),
                        link.clone(),
                    ));
                });
            }
            self.list.append(&row);
        }
        self.rendered = Some(key);
    }
}
