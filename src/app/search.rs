use super::{App, AppMsg, MainPage, style::icon};
use crate::{
    domain::{
        COMPOSE_PROJECT_LABEL, COMPOSE_SERVICE_LABEL, ComposeProjectName, ConnectionGeneration,
        ContainerId, ImageId, InventorySnapshot, NetworkId, VolumeName,
    },
    sync::InventoryStore,
};
use relm4::{
    ComponentSender, RelmWidgetExt,
    gtk::{self, gdk, glib, prelude::*},
};
use std::{collections::BTreeSet, rc::Rc};

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Key {
    Project(ComposeProjectName),
    Container(ContainerId),
    Image(ImageId),
    Volume(VolumeName),
    Network(NetworkId),
}

impl Key {
    pub(super) fn page(&self) -> MainPage {
        match self {
            Self::Project(_) | Self::Container(_) => MainPage::Containers,
            Self::Image(_) => MainPage::Images,
            Self::Volume(_) => MainPage::Volumes,
            Self::Network(_) => MainPage::Networks,
        }
    }

    fn group(&self) -> &'static str {
        match self {
            Self::Project(_) => "Projects",
            Self::Container(_) => "Containers",
            Self::Image(_) => "Images",
            Self::Volume(_) => "Volumes",
            Self::Network(_) => "Networks",
        }
    }

    pub(super) fn available(
        &self,
        generation: ConnectionGeneration,
        snapshot: &InventorySnapshot,
    ) -> bool {
        generation == snapshot.generation
            && match self {
                Self::Project(key) => snapshot.containers.values.iter().any(|c| {
                    c.labels
                        .get(COMPOSE_PROJECT_LABEL)
                        .is_some_and(|p| p == key.as_str())
                }),
                Self::Container(id) => snapshot.containers.values.iter().any(|c| c.id == *id),
                Self::Image(id) => snapshot.images.values.iter().any(|i| i.id == *id),
                Self::Volume(name) => snapshot.volumes.values.iter().any(|v| v.name == *name),
                Self::Network(id) => snapshot.networks.values.iter().any(|n| n.id == *id),
            }
    }
}

struct Hit {
    key: Key,
    title: String,
    short: String,
    description: String,
    terms: String,
}

impl Hit {
    fn new(key: Key, title: String, id: &str, extra: &str) -> Self {
        let description = [title.as_str(), extra, id]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let digest = id.strip_prefix("sha256:").unwrap_or(id);
        Self {
            key,
            title,
            short: digest.chars().take(12).collect(),
            terms: description.to_lowercase(),
            description,
        }
    }
}

fn results(snapshot: &InventorySnapshot) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut projects = BTreeSet::new();
    for c in &snapshot.containers.values {
        if let Some(key) = c
            .labels
            .get(COMPOSE_PROJECT_LABEL)
            .and_then(ComposeProjectName::new)
        {
            projects.insert(key);
        }
        let names = c
            .names
            .iter()
            .map(|n| n.trim_start_matches('/'))
            .collect::<Vec<_>>()
            .join(", ");
        let service = c
            .labels
            .get(COMPOSE_SERVICE_LABEL)
            .map_or("", String::as_str);
        hits.push(Hit::new(
            Key::Container(c.id.clone()),
            if names.is_empty() {
                "Unnamed container".into()
            } else {
                names
            },
            c.id.as_str(),
            service,
        ));
    }
    for key in projects {
        hits.push(Hit::new(
            Key::Project(key.clone()),
            key.as_str().into(),
            "",
            "",
        ));
    }
    for i in &snapshot.images.values {
        let title = if i.repository_tags.is_empty() {
            "Untagged image".into()
        } else {
            i.repository_tags.join(", ")
        };
        hits.push(Hit::new(
            Key::Image(i.id.clone()),
            title,
            i.id.as_str(),
            &i.digests.join("\n"),
        ));
    }
    for v in &snapshot.volumes.values {
        hits.push(Hit::new(
            Key::Volume(v.name.clone()),
            v.name.to_string(),
            "",
            "",
        ));
    }
    for n in &snapshot.networks.values {
        hits.push(Hit::new(
            Key::Network(n.id.clone()),
            n.name.clone(),
            n.id.as_str(),
            "",
        ));
    }
    hits.sort_by_cached_key(|hit| (hit.key.group(), hit.title.to_lowercase(), hit.key.clone()));
    hits
}

pub(super) fn button(
    root: &gtk::Window,
    store: InventoryStore,
    sender: &ComponentSender<App>,
) -> gtk::Button {
    let button = gtk::Button::builder()
        .valign(gtk::Align::Center)
        .focus_on_click(false)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(&gtk::Image::from_icon_name(icon(
        "wr-search-symbolic",
        "system-search-symbolic",
    )));
    content.append(&gtk::Label::new(Some("Search")));
    let shortcut = gtk::Label::new(Some("Ctrl K"));
    shortcut.add_css_class("dim-label");
    content.append(&shortcut);
    button.set_child(Some(&content));
    button.set_tooltip_text(Some("Search Engine resources (Ctrl K)"));
    button.update_property(&[gtk::accessible::Property::Label("Search Engine resources")]);
    let input = sender.input_sender().clone();
    button.connect_clicked(move |button| {
        let focus = button.root().and_then(|r| r.focus()).map(|w| w.downgrade());
        let popup = gtk::Popover::new();
        popup.set_halign(gtk::Align::End);
        popup.set_parent(button);
        let snapshot = store.current().snapshot;
        let input = input.clone();
        let entry = populate(&popup, &snapshot, move |key| {
            let _ = input.send(AppMsg::OpenSearch(snapshot.generation, key));
        });
        popup.connect_closed(move |popup| {
            popup.unparent();
            if let Some(widget) = focus.as_ref().and_then(glib::WeakRef::upgrade) {
                if let Some(text) = widget.downcast_ref::<gtk::Text>() {
                    text.grab_focus_without_selecting();
                } else {
                    widget.grab_focus();
                }
            }
        });
        popup.popup();
        entry.grab_focus();
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let menu = button.downgrade();
    keys.connect_key_pressed(move |_, key, _, mods| {
        if key.to_lower() == gdk::Key::k && mods == gdk::ModifierType::CONTROL_MASK {
            if let Some(menu) = menu.upgrade().filter(|button| {
                button
                    .last_child()
                    .is_none_or(|child| !child.is::<gtk::Popover>())
            }) {
                menu.emit_clicked();
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    root.add_controller(keys);
    button
}

// Freeze row identities for this opening. Inventory updates must never move a
// different resource under the user's pending Enter or pointer click.
fn populate(
    popup: &gtk::Popover,
    snapshot: &InventorySnapshot,
    open: impl Fn(Key) + 'static,
) -> gtk::SearchEntry {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_all(8);
    let entry = gtk::SearchEntry::new();
    entry.set_placeholder_text(Some("Name, service, tag or ID"));
    entry.update_property(&[gtk::accessible::Property::Label("Name, service, tag or ID")]);
    body.append(&entry);
    let list = gtk::ListBox::new();
    let scroll = gtk::ScrolledWindow::builder()
        .min_content_width(430)
        .min_content_height(360)
        .child(&list)
        .build();
    body.append(&scroll);
    popup.set_child(Some(&body));
    let empty = gtk::Label::new(Some("No matching Engine resources"));
    empty.add_css_class("dim-label");
    list.set_placeholder(Some(&empty));
    let hits = Rc::new(results(snapshot));
    let rows = hits
        .iter()
        .map(|hit| {
            let row = gtk::ListBoxRow::new();
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            line.set_margin_all(6);
            let title = gtk::Label::new(Some(&hit.title));
            title.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            title.set_xalign(0.);
            title.set_hexpand(true);
            line.append(&title);
            let short = gtk::Label::new(Some(&hit.short));
            short.add_css_class("monospace");
            line.append(&short);
            row.set_tooltip_text(Some(&hit.description));
            row.set_child(Some(&line));
            list.append(&row);
            row
        })
        .collect::<Vec<_>>();
    let groups = hits.clone();
    list.set_header_func(move |row, previous| {
        let group = |r: &gtk::ListBoxRow| groups[usize::try_from(r.index()).unwrap()].key.group();
        if previous.is_none_or(|p| group(p) != group(row)) {
            let header = gtk::Label::new(Some(group(row)));
            header.set_xalign(0.);
            header.set_margin_all(6);
            header.add_css_class("heading");
            row.set_header(Some(&header));
        } else {
            row.set_header(gtk::Widget::NONE);
        }
    });
    let weak = popup.downgrade();
    let targets = hits.clone();
    list.connect_row_activated(move |_, row| {
        if let Some(popup) = weak.upgrade() {
            let hit = &targets[usize::try_from(row.index()).unwrap()];
            popup.popdown();
            open(hit.key.clone());
        }
    });
    entry.connect_activate({
        let list = list.clone();
        move |_| {
            if let Some(row) = list.selected_row().filter(WidgetExt::get_visible) {
                row.emit_activate();
            }
        }
    });
    let weak = popup.downgrade();
    entry.connect_stop_search(move |_| {
        if let Some(popup) = weak.upgrade() {
            popup.popdown();
        }
    });
    connect_arrows(&entry, &list, &scroll);
    list.select_row(rows.first());
    entry.connect_changed(move |entry| {
        let query = entry.text().trim().to_lowercase();
        for (row, hit) in rows.iter().zip(hits.iter()) {
            row.set_visible(hit.terms.contains(&query));
        }
        list.select_row(rows.iter().find(|r| r.get_visible()));
        scroll.vadjustment().set_value(0.);
    });
    entry
}

fn connect_arrows(entry: &gtk::SearchEntry, list: &gtk::ListBox, scroll: &gtk::ScrolledWindow) {
    let arrows = gtk::EventControllerKey::new();
    arrows.set_propagation_phase(gtk::PropagationPhase::Capture);
    arrows.connect_key_pressed({
        let list = list.clone();
        let scroll = scroll.clone();
        move |_, key, _, _| {
            let step = match key {
                gdk::Key::Down => 1,
                gdk::Key::Up => -1,
                _ => return glib::Propagation::Proceed,
            };
            if let Some(selected) = list.selected_row() {
                let mut index = selected.index() + step;
                while index >= 0 {
                    let Some(row) = list.row_at_index(index) else {
                        break;
                    };
                    if row.get_visible() {
                        list.select_row(Some(&row));
                        let rect = row.allocation();
                        scroll
                            .vadjustment()
                            .clamp_page(f64::from(rect.y()), f64::from(rect.y() + rect.height()));
                        break;
                    }
                    index += step;
                }
            }
            glib::Propagation::Stop
        }
    });
    entry.add_controller(arrows);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{ContainerState, ContainerSummary, Labels};

    #[test]
    fn exact_identity_survives_similar_names_and_shared_prefixes() {
        let generation = ConnectionGeneration(2);
        let mut snapshot = InventorySnapshot::loading(generation);
        let replica = |suffix: &str| ContainerSummary {
            id: ContainerId::new(format!("0123456789ab{suffix}")).unwrap(),
            names: vec![format!("worker-{suffix}")],
            labels: Labels::from([
                (COMPOSE_PROJECT_LABEL.into(), "Demo".into()),
                (COMPOSE_SERVICE_LABEL.into(), "Queue".into()),
            ]),
            state: ContainerState::Running,
            image_reference: None,
            image_id: None,
            created_at: None,
            status: None,
            health: None,
            ports: vec![],
            mounts: vec![],
            networks: vec![],
        };
        snapshot.containers.values = vec![replica("11"), replica("1")];
        let hits = results(&snapshot);
        assert_eq!(hits.len(), 3);
        assert_eq!(hits.iter().filter(|h| h.terms.contains("queue")).count(), 2);
        let chosen = &hits.iter().find(|h| h.terms.contains("ab11")).unwrap().key;
        assert!(chosen.available(generation, &snapshot));
        assert!(!chosen.available(ConnectionGeneration(1), &snapshot));
        snapshot.containers.values.remove(0);
        assert!(!chosen.available(generation, &snapshot));
    }
}
