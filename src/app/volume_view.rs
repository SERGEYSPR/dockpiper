use super::resource_view::{append_field, clear, map_text, wrapped};
use super::{App, AppMsg, AppWidgets, Destination, row_actions::RowActions, style::icon};
use crate::domain::{
    ConnectionState, ContainerState, ResourceFreshness, VolumeDetails, VolumeName, VolumeView,
    project_volumes,
};
use relm4::ComponentSender;
use relm4::gtk::{self, pango, prelude::*};

pub(super) const UNATTACHED: &str = "is:unattached";

pub(super) fn create_button(
    window: &relm4::adw::ApplicationWindow,
    store: crate::sync::InventoryStore,
    sender: &ComponentSender<App>,
) -> gtk::Button {
    use crate::domain::NewVolume;
    use relm4::adw::{self, prelude::*};

    let button = gtk::Button::new();
    button.set_child(Some(
        &adw::ButtonContent::builder()
            .icon_name("list-add-symbolic")
            .label("Create volume")
            .build(),
    ));
    button.update_property(&[gtk::accessible::Property::Label("Create volume")]);
    button.add_css_class("suggested-action");
    button.set_hexpand(true);
    button.set_halign(gtk::Align::End);
    let window = window.downgrade();
    let input = sender.input_sender().clone();
    button.connect_clicked(move |_| {
        let Some(window) = window.upgrade() else { return };
        let snapshot = store.current().snapshot;
        let generation = snapshot.generation;
        let dialog = adw::MessageDialog::new(Some(&window), Some("Create volume"), Some(
            "Docker will use the local driver with default options and add a unique creation label."));
        dialog.add_responses(&[("cancel", "Cancel"), ("create", "Create volume")]);
        dialog.set_close_response("cancel");
        dialog.set_default_response(Some("create"));
        dialog.set_response_appearance("create", adw::ResponseAppearance::Suggested);
        dialog.set_response_enabled("create", false);

        let form = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let title = gtk::Label::new(Some("Volume name"));
        title.set_xalign(0.);
        title.add_css_class("heading");
        form.append(&title);
        let entry = gtk::Entry::new();
        entry.set_activates_default(true);
        entry.set_placeholder_text(Some("storefront_pgdata"));
        entry.update_property(&[gtk::accessible::Property::Label("Volume name")]);
        form.append(&entry);
        let hint = wrapped("Enter an unused name.");
        hint.set_selectable(false);
        form.append(&hint);
        let weak = dialog.downgrade();
        let validate = move |text: &str| {
            let request = NewVolume::parse(text)?;
            if snapshot.volumes.values.iter().any(|v| &v.name == request.name()) {
                return Err(NewVolume::duplicate());
            }
            Ok(request)
        };
        let check = validate.clone();
        entry.connect_changed(move |entry| {
            let Some(dialog) = weak.upgrade() else { return };
            let result = check(&entry.text());
            dialog.set_response_enabled("create", result.is_ok());
            if let Err(error) = result {
                hint.set_label(&error.safe_message);
                hint.add_css_class("error");
            } else {
                hint.set_label("Docker will check the name before creating the volume.");
                hint.remove_css_class("error");
            }
        });
        dialog.set_extra_child(Some(&form));
        entry.grab_focus();
        let input = input.clone();
        dialog.connect_response(None, move |_, response| {
            if response == "create"
                && let Ok(request) = validate(&entry.text())
            {
                let _ = input.send(AppMsg::CreateVolume(generation, request));
            }
        });
        dialog.present();
    });
    button
}

pub(super) fn update(
    app: &App,
    widgets: &mut AppWidgets,
    entering: bool,
    sender: &ComponentSender<App>,
) {
    let ready = app.can_create_volume();
    widgets.create_volume.set_sensitive(ready);
    widgets.create_volume.set_tooltip_text(if ready {
        None
    } else if app.volume_in_flight.is_some() {
        Some("A volume operation is in progress.")
    } else {
        Some("Connect and refresh volumes first.")
    });
    let snapshot = &app.view.snapshot;
    let volumes = project_volumes(&snapshot.volumes.values, &snapshot.containers.values);
    let visible = filter_volumes(&volumes, &app.volumes.query, snapshot.containers.freshness);
    let filtered = !app.volumes.query.trim().is_empty();
    let empty = super::feedback::empty_message(
        snapshot.volumes.freshness,
        filtered && !volumes.is_empty(),
        "volumes",
    );
    widgets.set_count(
        snapshot.volumes.freshness,
        visible.len(),
        volumes.len(),
        filtered,
    );

    let active = match &app.destination {
        Destination::Volume(detail) => volumes
            .iter()
            .find(|volume| volume.summary.name == detail.key)
            .map(|volume| (volume, detail)),
        _ => None,
    };
    if let Some((volume, detail)) = active {
        widgets.resource.set_label(detail.key.as_str());
        widgets.volume_details.update(
            volume,
            detail.value.as_ref(),
            detail.error.as_deref(),
            app,
            sender,
        );
    } else {
        widgets.volume_details.clear();
        let prompt = gtk::Label::new(Some(if visible.is_empty() {
            "No volume selected."
        } else {
            "Select a volume to see its details."
        }));
        prompt.add_css_class("dim-label");
        prompt.set_vexpand(true);
        prompt.set_wrap(true);
        widgets.volume_details.root.append(&prompt);
    }
    let rows = visible.iter().map(|volume| {
        (
            volume.summary.name.clone(),
            match &app.view.disk_usage {
                crate::domain::UsageState::Measured(data) => super::image_view::format_size(
                    data.volume_sizes.get(&volume.summary.name).copied(),
                ),
                crate::domain::UsageState::Unrequested => {
                    attachment_count(volume.attachments.len(), snapshot.containers.freshness)
                }
                crate::domain::UsageState::Stale => "Stale".into(),
                crate::domain::UsageState::Loading => "Measuring…".into(),
                crate::domain::UsageState::Unavailable => "Unavailable".into(),
            },
        )
    });
    widgets.volumes_list.update(
        rows,
        |key, count| volume_row(key, count, sender),
        app.volumes.selected.as_ref(),
        active.map(|(_, detail)| &detail.key),
        &empty,
        entering,
    );
}

pub(super) struct VolumeDetailsView {
    root: gtk::Box,
    selected: Option<SelectedVolume>,
}

struct SelectedVolume {
    files: super::volume_files::Files,
    name: VolumeName,
    actions: RowActions,
    remove: gtk::Button,
    fields: gtk::Box,
    inspect: gtk::Box,
    attachments: gtk::Box,
    metadata: Option<(
        crate::domain::VolumeSummary,
        Option<VolumeDetails>,
        Option<String>,
    )>,
}

impl VolumeDetailsView {
    pub(super) fn new() -> Self {
        Self {
            root: gtk::Box::new(gtk::Orientation::Vertical, 16),
            selected: None,
        }
    }

    fn clear(&mut self) {
        self.selected = None;
        clear(&self.root);
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    fn update(
        &mut self,
        volume: &VolumeView,
        details: Option<&VolumeDetails>,
        error: Option<&str>,
        app: &App,
        sender: &ComponentSender<App>,
    ) {
        let name = &volume.summary.name;
        if self
            .selected
            .as_ref()
            .is_none_or(|current| &current.name != name || current.files.changed(volume, app))
        {
            self.clear();
        }
        let current = self
            .selected
            .get_or_insert_with(|| SelectedVolume::new(&self.root, volume, app, sender));
        current.update_removal(volume, app);
        current.files.update(volume, app);
        clear(&current.attachments);
        append_attachments(
            &current.attachments,
            volume,
            app.view.snapshot.containers.freshness,
        );

        // Preserve selection and focus on metadata during container-only refreshes.
        let summary = &volume.summary;
        if current
            .metadata
            .as_ref()
            .is_some_and(|(previous, value, message)| {
                previous == summary && value.as_ref() == details && message.as_deref() == error
            })
        {
            return;
        }
        current.metadata = Some((summary.clone(), details.cloned(), error.map(str::to_owned)));
        clear(&current.fields);
        clear(&current.inspect);
        let driver = details
            .and_then(|d| d.driver.as_deref())
            .or(summary.driver.as_deref());
        let mount = details
            .and_then(|d| d.mount_point.as_deref())
            .or(summary.mount_point.as_deref());
        let created = details
            .and_then(|d| d.created_at.as_deref())
            .or(summary.created_at.as_deref());
        let scope = details
            .and_then(|d| d.scope.as_deref())
            .or(summary.scope.as_deref());

        let fields = gtk::Grid::new();
        append_field(&fields, 0, "Driver", driver);
        append_field(&fields, 1, "Scope", scope);
        append_field(&fields, 2, "Created", created);
        append_field(&fields, 3, "Mountpoint", mount);
        if let Some(path) = mount {
            let copy = gtk::Button::from_icon_name("edit-copy-symbolic");
            copy.set_valign(gtk::Align::Center);
            copy.set_tooltip_text(Some("Copy mountpoint"));
            copy.update_property(&[gtk::accessible::Property::Label("Copy mountpoint")]);
            let path = path.to_owned();
            copy.connect_clicked(move |button| button.clipboard().set_text(&path));
            fields.attach(&copy, 2, 6, 1, 1);
        }
        current.fields.append(&fields);
        let metadata = gtk::Grid::new();
        let labels = details.map_or(&summary.labels, |d| &d.labels);
        let options = details.map_or(&summary.options, |d| &d.options);
        let status = details.map_or(&summary.status, |d| &d.status);
        append_field(&metadata, 0, "Labels", Some(&map_text(labels)));
        append_field(&metadata, 1, "Driver options", Some(&map_text(options)));
        append_field(&metadata, 2, "Driver status", Some(&map_text(status)));
        current.inspect.append(&metadata);
        if details.is_none() {
            for page in [&current.fields, &current.inspect] {
                page.prepend(&wrapped(error.unwrap_or("Loading volume details…")));
            }
        }
    }
}

impl SelectedVolume {
    fn new(root: &gtk::Box, volume: &VolumeView, app: &App, sender: &ComponentSender<App>) -> Self {
        let name = &volume.summary.name;
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let title = gtk::Label::new(Some(name.as_str()));
        title.set_xalign(0.0);
        title.set_selectable(true);
        title.add_css_class("containers-page-title");
        title.set_hexpand(true);
        title.set_ellipsize(pango::EllipsizeMode::Middle);
        title.set_tooltip_text(Some(name.as_str()));
        title.set_max_width_chars(24);
        header.append(&title);

        let actions = RowActions::new(&format!("volume {name}"));
        actions.primary.set_visible(false);
        let remove = actions.removal("Remove volume", &format!("Remove volume {name}"));
        let target = name.clone();
        let input = sender.input_sender().clone();
        remove.connect_clicked(move |_| {
            let _ = input.send(AppMsg::RequestVolumeRemoval(target.clone()));
        });
        header.append(&actions.root);
        root.append(&header);

        let details = gtk::Box::new(gtk::Orientation::Vertical, 18);
        let fields = gtk::Box::new(gtk::Orientation::Vertical, 12);
        let attachments = gtk::Box::new(gtk::Orientation::Vertical, 18);
        details.append(&fields);
        details.append(&attachments);
        let inspect = gtk::Box::new(gtk::Orientation::Vertical, 12);
        let stack = gtk::Stack::new();
        stack.set_vhomogeneous(false);
        stack.add_titled(&details, Some("details"), "Details");
        let files = super::volume_files::Files::new(&stack, volume, app);
        stack.add_titled(&inspect, Some("inspect"), "Inspect");
        super::resource_view::append_switcher(root, &stack);
        Self {
            files,
            name: name.clone(),
            actions,
            remove,
            fields,
            attachments,
            inspect,
            metadata: None,
        }
    }

    fn update_removal(&self, volume: &VolumeView, app: &App) {
        let snapshot = &app.view.snapshot;
        let connected = matches!(app.view.connection, ConnectionState::Connected(_));
        let allowed = volume.can_remove(
            snapshot.volumes.freshness,
            snapshot.containers.freshness,
            connected,
        );
        let reason = if app.volume_in_flight.is_some() {
            Some("A volume operation is in progress.")
        } else if !volume.attachments.is_empty() {
            Some("Running or stopped containers are attached to this volume.")
        } else if !allowed {
            Some("A current volume and container inventory is required.")
        } else {
            None
        };
        self.remove.set_sensitive(reason.is_none());
        self.actions.set_hint(reason);
    }
}

fn append_attachments(parent: &gtk::Box, volume: &VolumeView, freshness: ResourceFreshness) {
    let title = gtk::Label::new(Some("Attached containers"));
    title.set_xalign(0.);
    title.add_css_class("title-3");
    title.set_margin_top(8);
    parent.append(&title);
    if freshness != ResourceFreshness::Fresh {
        parent.append(&wrapped(if volume.attachments.is_empty() {
            "Attachment information unavailable."
        } else {
            "Showing last known attachments."
        }));
    } else if volume.attachments.is_empty() {
        parent.append(&wrapped("No containers attached."));
    }
    if volume.attachments.is_empty() {
        return;
    }
    let grid = gtk::Grid::new();
    grid.add_css_class("workload-table");
    grid.set_overflow(gtk::Overflow::Hidden);
    for (column, heading) in (0..).zip(["Container", "Project", "Mount path", "Access"]) {
        let label = gtk::Label::new(Some(heading));
        label.add_css_class("workload-header");
        label.add_css_class("heading");
        label.set_xalign(0.);
        grid.attach(&label, column, 0, 1, 1);
    }
    grid.add_css_class("volume-attachments");
    for (row, mount) in (1..).step_by(2).zip(&volume.attachments) {
        let identity = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let name = wrapped(&mount.container_name);
        name.add_css_class("workload-primary");
        name.set_tooltip_text(Some(mount.container_id.as_str()));
        identity.append(&name);
        let state = wrapped(super::workload_view::state_text(&mount.state));
        state.add_css_class("workload-secondary");
        if mount.state == ContainerState::Running {
            state.add_css_class("status-running");
        }
        identity.append(&state);
        identity.set_valign(gtk::Align::Center);
        grid.attach(&identity, 0, row, 1, 1);
        let project = wrapped(mount.project.as_deref().unwrap_or("—"));
        grid.attach(&project, 1, row, 1, 1);
        let path = wrapped(mount.destination.as_deref().unwrap_or("Unknown"));
        path.set_hexpand(true);
        grid.attach(&path, 2, row, 1, 1);
        let access = wrapped(if mount.read_only {
            "Read only"
        } else {
            "Read/write"
        });
        grid.attach(&access, 3, row, 1, 1);
        if row > 1 {
            grid.attach(
                &gtk::Separator::new(gtk::Orientation::Horizontal),
                0,
                row - 1,
                4,
                1,
            );
        }
    }
    parent.append(&grid);
}

pub(super) fn filter_volumes<'a>(
    volumes: &'a [VolumeView],
    query: &str,
    freshness: ResourceFreshness,
) -> Vec<&'a VolumeView> {
    let query = query.trim().to_ascii_lowercase();
    volumes
        .iter()
        .filter(|volume| {
            if query == UNATTACHED {
                return freshness == ResourceFreshness::Fresh && volume.attachments.is_empty();
            }
            query.is_empty()
                || volume
                    .summary
                    .name
                    .as_str()
                    .to_ascii_lowercase()
                    .contains(&query)
                || volume
                    .summary
                    .driver
                    .as_deref()
                    .is_some_and(|driver| driver.to_ascii_lowercase().contains(&query))
                || volume.attachments.iter().any(|attachment| {
                    attachment
                        .container_name
                        .to_ascii_lowercase()
                        .contains(&query)
                        || attachment
                            .container_id
                            .as_str()
                            .to_ascii_lowercase()
                            .contains(&query)
                        || attachment
                            .destination
                            .as_deref()
                            .is_some_and(|path| path.to_ascii_lowercase().contains(&query))
                })
        })
        .collect()
}

fn volume_row(name: &VolumeName, count: &str, sender: &ComponentSender<App>) -> gtk::Button {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&gtk::Image::from_icon_name(icon(
        "wr-volume-symbolic",
        "drive-harddisk-symbolic",
    )));
    let label = gtk::Label::new(Some(name.as_str()));
    label.set_xalign(0.);
    label.set_hexpand(true);
    label.set_ellipsize(pango::EllipsizeMode::Middle);
    label.add_css_class("resource-name");
    row.append(&label);
    let hint = format!("{name} · {count}");
    let count = gtk::Label::new(Some(count));
    count.add_css_class("workload-secondary");
    row.append(&count);
    let button = gtk::Button::new();
    button.add_css_class("flat");
    button.set_hexpand(true);
    button.set_child(Some(&row));
    button.set_tooltip_text(Some(&hint));
    button.update_property(&[gtk::accessible::Property::Label(&format!(
        "Inspect volume {hint}"
    ))]);
    let input = sender.input_sender().clone();
    let key = name.clone();
    button.connect_clicked(move |_| {
        let _ = input.send(AppMsg::SelectVolume(key.clone()));
    });
    button
}

fn attachment_count(count: usize, freshness: ResourceFreshness) -> String {
    match freshness {
        ResourceFreshness::Fresh => format!("{count} attached"),
        ResourceFreshness::Stale | ResourceFreshness::Refreshing if count > 0 => {
            format!("{count} last known")
        }
        _ => "Unknown".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::{ResourceFreshness, attachment_count, filter_volumes};

    #[test]
    fn only_a_current_inventory_can_claim_zero_attachments() {
        assert_eq!(attachment_count(0, ResourceFreshness::Fresh), "0 attached");
        assert_eq!(
            attachment_count(0, ResourceFreshness::Unavailable),
            "Unknown"
        );
        assert_eq!(
            attachment_count(0, ResourceFreshness::Refreshing),
            "Unknown"
        );
        assert_eq!(
            attachment_count(2, ResourceFreshness::Stale),
            "2 last known"
        );
    }

    use crate::domain::{Labels, VolumeAttachment, VolumeName, VolumeSummary, VolumeView};
    use std::collections::BTreeMap;

    #[test]
    fn search_includes_volume_container_and_destination() {
        let view = VolumeView {
            summary: VolumeSummary {
                name: VolumeName::new("database-data").expect("name"),
                driver: Some("local".to_owned()),
                mount_point: None,
                created_at: None,
                scope: None,
                labels: Labels::new(),
                options: BTreeMap::new(),
                status: BTreeMap::new(),
            },
            attachments: vec![VolumeAttachment {
                container_id: crate::domain::ContainerId::new("abc123").expect("ID"),
                container_name: "postgres".to_owned(),
                project: None,
                state: crate::domain::ContainerState::Running,
                destination: Some("/var/lib/postgresql/data".to_owned()),
                read_only: false,
            }],
        };
        assert_eq!(
            filter_volumes(
                std::slice::from_ref(&view),
                "database",
                ResourceFreshness::Fresh
            )
            .len(),
            1
        );
        assert_eq!(
            filter_volumes(
                std::slice::from_ref(&view),
                "postgres",
                ResourceFreshness::Fresh
            )
            .len(),
            1
        );
        assert_eq!(
            filter_volumes(
                std::slice::from_ref(&view),
                "postgresql",
                ResourceFreshness::Fresh
            )
            .len(),
            1
        );
        assert_eq!(
            filter_volumes(&[view], "missing", ResourceFreshness::Fresh),
            Vec::<&VolumeView>::new()
        );
    }
}
