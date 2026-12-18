use super::{App, AppMsg, row_actions::RowActions, style::icon};
use crate::docker::registry::LocalTag;
use crate::domain::{
    ConnectionGeneration, ConnectionState, ContainerState, ImageDetails, ImageId, ImageView,
    ResourceFreshness,
};
use relm4::gtk::{self, pango, prelude::*};
use relm4::{ComponentSender, RelmWidgetExt, adw, adw::prelude::*};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Usage {
    #[default]
    All,
    Used,
    Unused,
}

impl Usage {
    fn matches(self, image: &ImageView, freshness: ResourceFreshness) -> bool {
        match self {
            Self::All => true,
            Self::Used => !image.references.is_empty(),
            Self::Unused => {
                image.references.is_empty()
                    && matches!(
                        freshness,
                        ResourceFreshness::Fresh | ResourceFreshness::Refreshing
                    )
            }
        }
    }
}

struct ImageColumns {
    groups: [gtk::SizeGroup; 7],
    width: Cell<f64>,
}

// Preserve repository, tags, usage and actions even on the collapsed rail.
const MIN_WIDTH: [f64; 7] = [0., 0., 640., 820., 735., 0., 0.];

impl ImageColumns {
    fn attach(&self, grid: &gtk::Grid, cells: [&gtk::Widget; 7]) {
        for (index, cell) in cells.into_iter().enumerate() {
            cell.set_hexpand(index < 6);
            cell.set_vexpand(true);
            cell.set_visible(self.width.get() >= MIN_WIDTH[index]);
            self.groups[index].add_widget(cell);
            grid.attach(cell, i32::try_from(index).unwrap(), 0, 1, 1);
        }
    }

    fn resize(&self, width: f64) {
        let old = self.width.replace(width);
        for (group, min) in self.groups.iter().zip(MIN_WIDTH) {
            if (width >= min) != (old >= min) {
                for widget in group.widgets() {
                    widget.set_visible(width >= min);
                }
            }
        }
    }
}

pub(super) struct ImagesView {
    root: gtk::Box,
    rows: gtk::Box,
    empty: gtk::Label,
    columns: Rc<ImageColumns>,
    by_id: BTreeMap<ImageId, ImageRow>,
}

impl ImagesView {
    pub(super) fn new(scroll: &gtk::ScrolledWindow) -> Self {
        let columns = Rc::new(ImageColumns {
            groups: std::array::from_fn(|_| gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal)),
            width: Cell::new(0.),
        });
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_valign(gtk::Align::Start);
        root.set_overflow(gtk::Overflow::Hidden);
        root.add_css_class("workload-table");
        root.add_css_class("images-table");
        root.set_accessible_role(gtk::AccessibleRole::Grid);
        let header = table_grid("workload-header");
        let labels = [
            "Repository",
            "Tag",
            "Image ID",
            "Created",
            "Size",
            "Usage",
            "Actions",
        ]
        .map(|text| {
            let label = cell(text);
            label.set_accessible_role(gtk::AccessibleRole::ColumnHeader);
            label.add_css_class("heading");
            label
        });
        labels[0].set_margin_start(32);
        columns.attach(&header, labels.each_ref().map(Cast::upcast_ref));
        root.append(&header);
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
        rows.set_accessible_role(gtk::AccessibleRole::RowGroup);
        root.append(&rows);
        let empty = cell("");
        empty.set_wrap(true);
        empty.set_ellipsize(pango::EllipsizeMode::None);
        empty.add_css_class("dim-label");
        empty.set_margin_all(24);
        rows.append(&empty);

        let table = root.downgrade();
        let layout = columns.clone();
        scroll.hadjustment().connect_changed(move |adjustment| {
            let width = adjustment.page_size();
            layout.resize(width);
            if let Some(table) = table.upgrade() {
                if width >= 1150. {
                    table.add_css_class("spacious");
                } else {
                    table.remove_css_class("spacious");
                }
            }
        });
        Self {
            root,
            rows,
            empty,
            columns,
            by_id: BTreeMap::new(),
        }
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    pub(super) fn update(
        &mut self,
        images: &[ImageView],
        app: &App,
        sender: &ComponentSender<App>,
    ) -> Vec<(ImageId, gtk::Button)> {
        let snapshot = &app.view.snapshot;
        let visible = filter_images(
            images,
            &app.images.query,
            app.image_usage,
            snapshot.containers.freshness,
        );
        self.empty.set_visible(visible.is_empty());
        if visible.is_empty() {
            self.empty.set_label(&super::feedback::empty_message(
                snapshot.images.freshness,
                !images.is_empty(),
                "images",
            ));
        }
        let mut previous = None;
        let mut buttons = Vec::with_capacity(visible.len());
        let mut old = std::mem::take(&mut self.by_id);
        for image in visible {
            let mut row = old.remove(&image.image_id).unwrap_or_else(|| {
                let row = ImageRow::new(&image.image_id, &self.columns, sender);
                self.rows.append(&row.root);
                row
            });
            row.update(image, app);
            self.rows.reorder_child_after(&row.root, previous.as_ref());
            previous = Some(row.root.clone());
            buttons.push((image.image_id.clone(), row.name.clone()));
            self.by_id.insert(image.image_id.clone(), row);
        }
        for row in old.into_values() {
            self.rows.remove(&row.root);
        }
        buttons
    }
}

pub(super) struct ImageDetailsView {
    root: gtk::Box,
    references: gtk::Box,
    consumers: gtk::Box,
    metadata: gtk::Box,
    hint: gtk::Label,
    buttons: Vec<gtk::Button>,
    rendered: Option<ImageView>,
    inspection: Option<Result<ImageDetails, String>>,
}

impl ImageDetailsView {
    pub(super) fn new() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        let references = card();
        let consumers = card();
        let metadata = card();
        for section in [&references, &consumers, &metadata] {
            root.append(section);
        }
        let hint = wrapped("");
        hint.add_css_class("dim-label");
        Self {
            root,
            references,
            consumers,
            metadata,
            hint,
            buttons: Vec::new(),
            rendered: None,
            inspection: None,
        }
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    pub(super) fn update(
        &mut self,
        image: &ImageView,
        detail: &super::Detail<ImageId, ImageDetails>,
        app: &App,
        sender: &ComponentSender<App>,
    ) {
        let changed = self.rendered.as_ref() != Some(image);
        if changed {
            self.rendered = Some(image.clone());
            self.update_references(image, sender);
            self.update_consumers(image, app, sender);
        } else if image.references.is_empty() {
            self.update_consumers(image, app, sender);
        }
        let reason = removal_blocker(image, app);
        self.hint.set_visible(reason.is_some());
        self.hint.set_label(reason.unwrap_or_default());
        for button in &self.buttons {
            button.set_sensitive(reason.is_none());
        }
        let inspection = detail
            .value
            .as_ref()
            .map(Ok)
            .or_else(|| detail.error.as_ref().map(Err));
        if changed || self.inspection.as_ref().map(Result::as_ref) != inspection {
            self.inspection = inspection.map(|result| result.cloned().map_err(Clone::clone));
            self.update_metadata(image, detail);
        }
    }

    fn update_references(&mut self, image: &ImageView, sender: &ComponentSender<App>) {
        clear(&self.references);
        self.buttons.clear();
        let identity = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let title = wrapped(image_display_name(image));
        title.add_css_class("title-3");
        title.set_hexpand(true);
        identity.append(&title);
        let copy = gtk::Button::with_label("Copy ID");
        copy.set_valign(gtk::Align::Center);
        let id = image.image_id.clone();
        copy.connect_clicked(move |button| button.clipboard().set_text(id.as_str()));
        identity.append(&copy);
        self.references.append(&identity);
        let id = wrapped(image.image_id.as_str());
        id.add_css_class("monospace");
        id.add_css_class("dim-label");
        self.references.append(&id);
        self.references.append(&heading(if image.dangling {
            "Removal target"
        } else {
            "Repository tags"
        }));
        let dangling = image.dangling.then_some(image.image_id.as_str());
        for reference in image.tags.iter().map(String::as_str).chain(dangling) {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let name = wrapped(reference);
            name.set_hexpand(true);
            row.append(&name);
            let remove = gtk::Button::with_label(if image.dangling {
                "Remove image…"
            } else {
                "Remove tag…"
            });
            remove.set_valign(gtk::Align::Center);
            remove.add_css_class("flat");
            remove.add_css_class("error");
            remove.update_property(&[gtk::accessible::Property::Label(&format!(
                "Remove {reference}"
            ))]);
            let input = sender.input_sender().clone();
            let id = image.image_id.clone();
            let target = reference.to_owned();
            remove.connect_clicked(move |_| {
                let _ = input.send(AppMsg::RequestImageRemoval(id.clone(), target.clone()));
            });
            row.append(&remove);
            self.buttons.push(remove);
            self.references.append(&row);
        }
        self.references.append(&self.hint);
        append_field(&self.references, "Digests", &list_or_dash(&image.digests));
    }

    fn update_consumers(&self, image: &ImageView, app: &App, sender: &ComponentSender<App>) {
        clear(&self.consumers);
        self.consumers
            .append(&heading("Containers using this image"));
        if image.references.is_empty() {
            let known = Usage::Unused.matches(image, app.view.snapshot.containers.freshness);
            self.consumers.append(&wrapped(if known {
                "No containers"
            } else {
                "Usage unavailable"
            }));
        }
        for reference in &image.references {
            let button = gtk::Button::new();
            let label = cell(&format!(
                "{} · {}",
                reference.display_name,
                state_text(&reference.state)
            ));
            button.set_child(Some(&label));
            button.add_css_class("flat");
            button.add_css_class("workload-name-button");
            button.set_tooltip_text(Some(reference.container_id.as_str()));
            let input = sender.input_sender().clone();
            let id = reference.container_id.clone();
            button.connect_clicked(move |_| {
                let _ = input.send(AppMsg::SelectContainer(id.clone()));
            });
            self.consumers.append(&button);
        }
    }

    fn update_metadata(&self, image: &ImageView, detail: &super::Detail<ImageId, ImageDetails>) {
        let metadata = &self.metadata;
        clear(metadata);
        let summary = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        summary.set_homogeneous(true);
        append_field(&summary, "Created", &format_created(image.created_at));
        append_field(&summary, "Size", &format_size(image.size_bytes));
        metadata.append(&summary);
        match (&detail.value, &detail.error) {
            (Some(details), _) => {
                append_field(
                    &summary,
                    "Platform",
                    &format!(
                        "{} / {}",
                        details.operating_system.as_deref().unwrap_or("unavailable"),
                        details.architecture.as_deref().unwrap_or("unavailable")
                    ),
                );
                append_field(
                    metadata,
                    "Exposed ports",
                    &list_or_dash(&details.exposed_ports),
                );
                let labels = details
                    .labels
                    .iter()
                    .map(|(key, value)| format!("{key}={value}"))
                    .collect::<Vec<_>>();
                append_field(metadata, "Labels", &list_or_dash(&labels));
            }
            (None, Some(error)) => append_field(metadata, "Inspect error", error),
            (None, None) => append_field(metadata, "Image details", "Loading…"),
        }
    }
}

fn card() -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
    section.add_css_class("image-details-card");
    section
}

fn clear(section: &gtk::Box) {
    while let Some(child) = section.first_child() {
        section.remove(&child);
    }
}

fn heading(name: &str) -> gtk::Label {
    let label = wrapped(name);
    label.add_css_class("heading");
    label.set_selectable(false);
    label
}

pub(super) fn wrapped(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.);
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::WordChar);
    // A soft hyphen could look like part of an exact reference or digest.
    let attributes = pango::AttrList::new();
    attributes.insert(pango::AttrInt::new_insert_hyphens(false));
    label.set_attributes(Some(&attributes));
    label.set_selectable(true);
    label
}

fn filter_images<'a>(
    images: &'a [ImageView],
    query: &str,
    usage: Usage,
    freshness: ResourceFreshness,
) -> Vec<&'a ImageView> {
    let query = query.trim().to_ascii_lowercase();
    images
        .iter()
        .filter(|image| usage.matches(image, freshness))
        .filter(|image| {
            query.is_empty()
                || (image.dangling && "dangling image".contains(&query))
                || image
                    .image_id
                    .as_str()
                    .to_ascii_lowercase()
                    .contains(&query)
                || image
                    .tags
                    .iter()
                    .chain(image.digests.iter())
                    .any(|value| value.to_ascii_lowercase().contains(&query))
                || image.references.iter().any(|reference| {
                    reference.display_name.to_ascii_lowercase().contains(&query)
                        || reference
                            .container_id
                            .as_str()
                            .to_ascii_lowercase()
                            .contains(&query)
                })
        })
        .collect()
}

struct ImageRow {
    root: gtk::Grid,
    name: gtk::Button,
    repositories: gtk::Box,
    tags: gtk::Box,
    created: gtk::Label,
    size: gtk::Label,
    usage: gtk::Label,
    actions: RowActions,
    tag: gtk::Button,
    push: gtk::Button,
    generation: Rc<Cell<ConnectionGeneration>>,
    remove: gtk::Button,
    target: Rc<RefCell<String>>,
    displayed_tags: Option<Vec<String>>,
}

impl ImageRow {
    fn new(id: &ImageId, columns: &ImageColumns, sender: &ComponentSender<App>) -> Self {
        let root = table_grid("workload-row");
        let name = gtk::Button::new();
        name.add_css_class("flat");
        name.add_css_class("workload-name-button");
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let icon =
            gtk::Image::from_icon_name(icon("wr-image-symbolic", "image-x-generic-symbolic"));
        icon.set_pixel_size(22);
        icon.add_css_class("app-mark");
        content.append(&icon);
        let repositories = gtk::Box::new(gtk::Orientation::Vertical, 4);
        repositories.set_valign(gtk::Align::Center);
        content.append(&repositories);
        name.set_child(Some(&content));
        let tags = gtk::Box::new(gtk::Orientation::Vertical, 4);
        tags.set_valign(gtk::Align::Center);
        let short = cell(short_id(id.as_str()));
        short.set_tooltip_text(Some(id.as_str()));
        let created = cell("");
        let size = cell("");
        let usage = cell("");
        let actions = RowActions::new(id.as_str());
        actions.primary.set_visible(false);
        actions.root.set_halign(gtk::Align::End);
        let inspect = actions.item(
            "dialog-information-symbolic",
            "Inspect",
            &format!("Inspect image {id}"),
        );
        for button in [&name, &inspect] {
            let id = id.clone();
            let input = sender.input_sender().clone();
            button.connect_clicked(move |_| {
                let _ = input.send(AppMsg::SelectImage(id.clone()));
            });
        }
        add_run(&actions, id, sender);
        add_copy_id(&actions, id);
        let tag = actions.item("list-add-symbolic", "Tag…", &format!("Tag image {id}"));
        let generation = Rc::new(Cell::new(ConnectionGeneration(0)));
        let current = generation.clone();
        let source = id.clone();
        let input = sender.input_sender().clone();
        tag.connect_clicked(move |button| {
            if let Some(window) = button.root().and_downcast::<gtk::Window>() {
                present_tag(&window, current.get(), source.clone(), input.clone());
            }
        });
        let push = actions.item("go-up-symbolic", "Push…", &format!("Push image {id}"));
        let current = generation.clone();
        let source = id.clone();
        let input = sender.input_sender().clone();
        push.connect_clicked(move |_| {
            let _ = input.send(AppMsg::Registry(super::registry_view::Message::ChoosePush(
                current.get(),
                source.clone(),
            )));
        });
        let remove = actions.removal("Remove", "Remove image reference");
        // Resolve mutable tags at activation, including when a refresh kept the menu open.
        let target = Rc::new(RefCell::new(String::new()));
        let reference = target.clone();
        let input = sender.input_sender().clone();
        let id = id.clone();
        remove.connect_clicked(move |_| {
            let _ = input.send(AppMsg::RequestImageRemoval(
                id.clone(),
                reference.borrow().clone(),
            ));
        });
        columns.attach(
            &root,
            [
                name.upcast_ref(),
                tags.upcast_ref(),
                short.upcast_ref(),
                created.upcast_ref(),
                size.upcast_ref(),
                usage.upcast_ref(),
                actions.root.upcast_ref(),
            ],
        );
        Self {
            root,
            name,
            repositories,
            tags,
            created,
            size,
            usage,
            actions,
            tag,
            push,
            generation,
            remove,
            target,
            displayed_tags: None,
        }
    }

    fn update(&mut self, image: &ImageView, app: &App) {
        if self.displayed_tags.as_ref() != Some(&image.tags) {
            self.displayed_tags = Some(image.tags.clone());
            self.update_tags(image);
        }
        let references = image_references_text(image);
        self.name
            .update_property(&[gtk::accessible::Property::Label(&format!(
                "Inspect image {} ({})",
                image_display_name(image),
                image.image_id
            ))]);
        self.name
            .set_tooltip_text(Some(&format!("{references}\n{}", image.image_id)));
        self.created.set_label(&relative_age(image.created_at));
        self.created
            .set_tooltip_text(Some(&format_created(image.created_at)));
        self.size.set_label(&format_size(image.size_bytes));
        let snapshot = &app.view.snapshot;
        let freshness = snapshot.containers.freshness;
        let count = image.references.len();
        let usage = match count {
            0 if !Usage::Unused.matches(image, freshness) => "Unknown".to_owned(),
            0 => "Unused".to_owned(),
            1 => "1 container".to_owned(),
            _ => format!("{count} containers"),
        };
        self.usage.set_label(&usage);
        self.usage.set_tooltip_text(Some(&if count == 0 {
            usage
        } else {
            references_text(image)
        }));
        self.generation.set(snapshot.generation);
        self.tag.set_sensitive(app.can_write_image());
        self.push
            .set_sensitive(!app.view.remote() && app.can_write_image());
        let target = image.preferred_removal_target();
        self.remove.set_tooltip_text(Some(&target));
        self.remove
            .update_property(&[gtk::accessible::Property::Label(&format!(
                "Remove image reference {target}"
            ))]);
        self.target.replace(target);
        let reason = removal_blocker(image, app);
        self.remove.set_sensitive(reason.is_none());
        self.actions.set_hint(reason);
    }

    fn update_tags(&self, image: &ImageView) {
        for column in [&self.repositories, &self.tags] {
            while let Some(child) = column.first_child() {
                column.remove(&child);
            }
        }
        if image.dangling {
            self.append_reference("Dangling image", None);
        }
        for reference in &image.tags {
            let (repo, tag) = split_tag(reference);
            self.append_reference(repo, tag);
        }
    }

    fn append_reference(&self, repo: &str, tag: Option<&str>) {
        let repository = cell(repo);
        repository.add_css_class("workload-primary");
        repository.set_max_width_chars(28);
        self.repositories.append(&repository);
        let chip = cell(tag.unwrap_or("—"));
        chip.set_max_width_chars(14);
        chip.set_halign(gtk::Align::Start);
        chip.set_tooltip_text(tag);
        if tag.is_some() {
            chip.add_css_class("image-tag");
        }
        self.tags.append(&chip);
        let line = gtk::SizeGroup::new(gtk::SizeGroupMode::Vertical);
        line.add_widget(&repository);
        line.add_widget(&chip);
    }
}

fn add_run(actions: &RowActions, id: &ImageId, sender: &ComponentSender<App>) {
    let run = actions.item(
        "media-playback-start-symbolic",
        "Run…",
        &format!("Run image {id}"),
    );
    let source = id.clone();
    let input = sender.input_sender().clone();
    run.connect_clicked(move |_| {
        let _ = input.send(AppMsg::OpenRun(Some(source.clone())));
    });
}

fn add_copy_id(actions: &RowActions, id: &ImageId) {
    let copy = actions.item(
        "edit-copy-symbolic",
        "Copy ID",
        &format!("Copy image ID {id}"),
    );
    let full = id.clone();
    copy.connect_clicked(move |button| button.clipboard().set_text(full.as_str()));
}

fn present_tag(
    window: &gtk::Window,
    generation: ConnectionGeneration,
    source: ImageId,
    input: relm4::Sender<AppMsg>,
) {
    let dialog = adw::MessageDialog::new(
        Some(window),
        Some("Tag local image"),
        Some(
            "Adds a local name without uploading. Existing tags are rejected. Avoid concurrent changes from other clients.",
        ),
    );
    dialog.add_responses(&[("cancel", "Cancel"), ("tag", "Add tag")]);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.set_response_appearance("tag", adw::ResponseAppearance::Suggested);
    dialog.set_response_enabled("tag", false);

    let form = gtk::Box::new(gtk::Orientation::Vertical, 8);
    form.append(&heading("Source image ID"));
    let id = wrapped(source.as_str());
    id.add_css_class("monospace");
    form.append(&id);
    let entry = |name, hint| {
        let field = gtk::Entry::new();
        field.update_property(&[gtk::accessible::Property::Label(name)]);
        field.set_placeholder_text(Some(hint));
        form.append(&heading(name));
        form.append(&field);
        field
    };
    let repository = entry("Repository", "team/app or 127.0.0.1:5000/team/app");
    let tag = entry("Tag", "v1");
    let preview = wrapped("Enter an unused repository and tag.");
    preview.set_selectable(false);
    form.append(&preview);
    for field in [&repository, &tag] {
        let dialog = dialog.downgrade();
        let preview = preview.clone();
        let repository = repository.downgrade();
        let tag = tag.downgrade();
        field.connect_changed(move |_| {
            let (Some(dialog), Some(repository), Some(tag)) =
                (dialog.upgrade(), repository.upgrade(), tag.upgrade())
            else {
                return;
            };
            let target = LocalTag::new(&repository.text(), &tag.text());
            dialog.set_response_enabled("tag", target.is_ok());
            match target {
                Ok(target) => preview.set_label(&target.exact()),
                Err(error) => preview.set_label(&error.safe_message),
            }
        });
    }
    dialog.set_extra_child(Some(&form));
    repository.grab_focus();
    dialog.connect_response(None, move |_, response| {
        if response == "tag"
            && let Ok(target) = LocalTag::new(&repository.text(), &tag.text())
        {
            let _ = input.send(AppMsg::TagImage(generation, source.clone(), target));
        }
    });
    dialog.present();
}

fn removal_blocker(image: &ImageView, app: &App) -> Option<&'static str> {
    let snapshot = &app.view.snapshot;
    let freshness = snapshot.containers.freshness;
    if app.registry.transferring {
        Some("An image transfer is in progress.")
    } else if app.image_in_flight.is_some() {
        Some("An image change is in progress.")
    } else if !image.references.is_empty() {
        Some("Remove the referencing containers first, including stopped containers.")
    } else if !image.can_remove(
        snapshot.images.freshness,
        freshness,
        matches!(app.view.connection, ConnectionState::Connected(_)),
    ) {
        Some("Connect and refresh images and containers before removing.")
    } else {
        None
    }
}

fn split_tag(reference: &str) -> (&str, Option<&str>) {
    match reference.rsplit_once(':') {
        Some((repo, tag)) if !tag.contains('/') => (repo, Some(tag)),
        _ => (reference, None),
    }
}

fn short_id(id: &str) -> &str {
    let digest = id.strip_prefix("sha256:").unwrap_or(id);
    digest.get(..12).unwrap_or(digest)
}

fn table_grid(class: &str) -> gtk::Grid {
    let grid = gtk::Grid::new();
    grid.set_accessible_role(gtk::AccessibleRole::Row);
    grid.set_column_spacing(16);
    grid.set_hexpand(true);
    grid.add_css_class(class);
    grid
}

fn cell(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label
}

fn append_field(parent: &gtk::Box, name: &str, value: &str) {
    let field = gtk::Box::new(gtk::Orientation::Vertical, 2);
    field.append(&heading(name));
    field.append(&wrapped(value));
    parent.append(&field);
}

fn image_display_name(image: &ImageView) -> &str {
    image.tags.first().map_or("Dangling image", String::as_str)
}

fn image_references_text(image: &ImageView) -> String {
    let tags = if image.tags.is_empty() {
        "Dangling image".to_owned()
    } else {
        image.tags.join(", ")
    };
    if image.digests.is_empty() {
        tags
    } else {
        format!("{tags}\n{}", image.digests.join(", "))
    }
}

fn references_text(image: &ImageView) -> String {
    if image.references.is_empty() {
        return "None".to_owned();
    }
    image
        .references
        .iter()
        .map(|reference| {
            format!(
                "{} ({})",
                reference.display_name,
                state_text(&reference.state)
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn state_text(state: &ContainerState) -> &'static str {
    match state {
        ContainerState::Created => "created",
        ContainerState::Running => "running",
        ContainerState::Paused => "paused",
        ContainerState::Restarting => "restarting",
        ContainerState::Removing => "removing",
        ContainerState::Exited => "stopped",
        ContainerState::Dead => "dead",
        ContainerState::Unknown(_) => "unknown",
    }
}

fn list_or_dash(values: &[String]) -> String {
    if values.is_empty() {
        "—".to_owned()
    } else {
        values.join("\n")
    }
}

pub(super) fn format_size(size: Option<i64>) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let Some(size) = size.and_then(|value| u64::try_from(value).ok()) else {
        return "Unavailable".to_owned();
    };
    #[allow(clippy::cast_precision_loss)]
    let mut value = size as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{size} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn format_created(created_at: Option<i64>) -> String {
    let relative = relative_age(created_at);
    match created_at {
        Some(time) => format!("{relative} · Unix {time}"),
        None => relative,
    }
}

fn relative_age(created_at: Option<i64>) -> String {
    let Some(created_at) = created_at else {
        return "Unavailable".to_owned();
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let Ok(created_at_unsigned) = u64::try_from(created_at) else {
        return format!("Unix {created_at}");
    };
    let age = now.saturating_sub(created_at_unsigned);
    if age < 60 {
        format!("{age}s ago")
    } else if age < 3_600 {
        format!("{}m ago", age / 60)
    } else if age < 86_400 {
        format!("{}h ago", age / 3_600)
    } else {
        format!("{}d ago", age / 86_400)
    }
}

#[cfg(test)]
mod tests {
    use super::{ResourceFreshness, Usage, filter_images, format_size, short_id, split_tag};
    use crate::domain::{ContainerReference, ContainerState, ImageId, ImageView};

    fn image() -> ImageView {
        ImageView {
            image_id: ImageId::new("sha256:abcdef").expect("ID"),
            tags: vec!["registry.example/demo:latest".to_owned()],
            digests: vec!["registry.example/demo@sha256:123".to_owned()],
            created_at: None,
            size_bytes: None,
            dangling: false,
            references: vec![ContainerReference {
                container_id: crate::domain::ContainerId::new("container-id").expect("ID"),
                display_name: "stopped-worker".to_owned(),
                state: ContainerState::Exited,
            }],
        }
    }

    #[test]
    fn search_includes_identity_tags_digests_and_container_usage() {
        let images = [image()];
        for query in ["abcdef", "demo:latest", "sha256:123", "stopped-worker"] {
            assert_eq!(
                filter_images(&images, query, Usage::All, ResourceFreshness::Fresh).len(),
                1,
                "query {query}"
            );
        }
        assert_eq!(
            filter_images(&images, "missing", Usage::All, ResourceFreshness::Fresh),
            Vec::<&ImageView>::new()
        );
    }

    #[test]
    fn registry_ports_and_digest_prefixes_are_not_tags() {
        assert_eq!(
            split_tag("host:5000/demo:v1"),
            ("host:5000/demo", Some("v1"))
        );
        assert_eq!(split_tag("host:5000/demo"), ("host:5000/demo", None));
        assert_eq!(short_id("sha256:0123456789abcdef"), "0123456789ab");
        assert_eq!(format_size(None), "Unavailable");
        assert_eq!(format_size(Some(-1)), "Unavailable");
    }

    #[test]
    fn usage_includes_stopped_references_and_combines_with_tag_search() {
        let mut used = image();
        used.tags.push("host:5000/demo:stable".into());
        let mut dangling = image();
        dangling.tags.clear();
        dangling.references.clear();
        dangling.dangling = true;
        dangling.image_id = ImageId::new("sha256:other").unwrap();
        let images = [used, dangling];
        let fresh = ResourceFreshness::Fresh;
        assert_eq!(
            filter_images(&images, "STABLE", Usage::Used, fresh),
            [&images[0]]
        );
        assert_eq!(
            filter_images(&images, "stable", Usage::Unused, fresh),
            Vec::<&ImageView>::new()
        );
        assert_eq!(
            filter_images(&images, "dangling", Usage::Unused, fresh),
            [&images[1]]
        );
        assert_eq!(
            filter_images(&images, "", Usage::Unused, ResourceFreshness::Unavailable),
            Vec::<&ImageView>::new()
        );
    }
}
