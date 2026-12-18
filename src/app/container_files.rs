use super::{App, InspectionState, InspectionTab};
use crate::{
    docker::container_files::{Contents, Kind},
    domain::{
        ConnectionGeneration, ConnectionState, ContainerId, ResourceCategoryKind, ResourceFreshness,
    },
    sync::SyncHandle,
};
use relm4::adw::prelude::*;
use relm4::gtk;
use std::{cell::RefCell, rc::Rc};
use tokio_util::sync::CancellationToken;

const HELP: &str = "Read-only · Enter a directory or file path. Text previews up to 64 KiB. Files may contain secrets.";

struct Target {
    generation: ConnectionGeneration,
    page: u64,
    id: ContainerId,
    sync: SyncHandle,
    runtime: tokio::runtime::Handle,
}

pub(super) struct Files(Rc<Browser>);
struct Browser {
    path: gtk::Entry,
    up: gtk::Button,
    read: gtk::Button,
    cancel: gtk::Button,
    status: gtk::Label,
    scroll: gtk::ScrolledWindow,
    target: RefCell<Option<Target>>,
    token: RefCell<CancellationToken>,
}

impl Files {
    pub(super) fn new(stack: &gtk::Stack) -> Self {
        let page = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let up = gtk::Button::with_label("Up");
        let path = gtk::Entry::builder().text("/").hexpand(true).build();
        path.set_enable_undo(false);
        path.update_property(&[gtk::accessible::Property::Label("Container path")]);
        let read = gtk::Button::with_label("Open path");
        read.add_css_class("suggested-action");
        let cancel = gtk::Button::with_label("Cancel");
        cancel.set_visible(false);
        bar.append(&up);
        bar.append(&path);
        bar.append(&read);
        bar.append(&cancel);
        page.append(&bar);
        let status = super::resource_view::wrapped(HELP);
        page.append(&status);
        let scroll = gtk::ScrolledWindow::builder().vexpand(true).build();
        scroll.add_css_class("workload-table");
        page.append(&scroll);
        stack.add_titled(&page, Some("files"), "Files");
        let browser = Rc::new(Browser {
            path,
            up,
            read,
            cancel,
            status,
            scroll,
            target: RefCell::default(),
            token: RefCell::default(),
        });
        let weak = Rc::downgrade(&browser);
        browser.path.connect_changed(move |_| {
            if let Some(b) = weak.upgrade() {
                b.reset(HELP);
            }
        });
        let weak = Rc::downgrade(&browser);
        browser.path.connect_activate(move |_| {
            if let Some(b) = weak.upgrade() {
                b.open();
            }
        });
        let weak = Rc::downgrade(&browser);
        browser.read.connect_clicked(move |_| {
            if let Some(b) = weak.upgrade() {
                b.open();
            }
        });
        let weak = Rc::downgrade(&browser);
        browser.cancel.connect_clicked(move |_| {
            if let Some(b) = weak.upgrade() {
                b.reset("Read cancelled.");
            }
        });
        let weak = Rc::downgrade(&browser);
        browser.up.connect_clicked(move |_| {
            if let Some(b) = weak.upgrade() {
                let path = b.path.text();
                let parent = path
                    .trim_end_matches('/')
                    .rsplit_once('/')
                    .map_or("", |(parent, _)| parent);
                b.path
                    .set_text(if parent.is_empty() { "/" } else { parent });
                b.open();
            }
        });
        Self(browser)
    }

    pub(super) fn clear(&self) {
        let b = &self.0;
        if b.target.take().is_some() {
            b.path.set_text("/");
            b.reset(HELP);
        }
    }

    pub(super) fn update(&self, app: &App, inspection: &InspectionState) {
        if inspection.active_tab != InspectionTab::Files {
            self.clear();
            return;
        }
        let b = &self.0;
        let generation = app.view.snapshot.generation;
        let page = inspection.page_generation;
        let id = &inspection.selection.container_id;
        let current = b
            .target
            .borrow()
            .as_ref()
            .is_some_and(|t| t.generation == generation && t.page == page && &t.id == id);
        let ready = app.can_mutate(ResourceCategoryKind::Containers);
        b.read.set_sensitive(ready);
        b.up.set_sensitive(ready && b.path.text() != "/");
        if current
            && (ready
                || (!app.settings.switching()
                    && matches!(app.view.connection, ConnectionState::Connected(_))
                    && app.view.snapshot.containers.freshness == ResourceFreshness::Refreshing))
        {
            return;
        }
        b.path.set_sensitive(ready);
        self.clear();
        if ready {
            b.target.replace(Some(Target {
                generation,
                page,
                id: id.clone(),
                sync: app.sync.for_generation(generation),
                runtime: app.runtime.handle().clone(),
            }));
            b.reset(HELP);
        } else {
            b.status
                .set_label("Connect and refresh containers before reading files.");
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        self.token.get_mut().cancel();
    }
}

impl Browser {
    fn reset(&self, message: &str) {
        self.token.replace(CancellationToken::new()).cancel();
        self.scroll.set_child(None::<&gtk::Widget>);
        self.status.set_label(message);
        self.cancel.set_visible(false);
        self.read.set_visible(true);
        self.up
            .set_sensitive(self.read.is_sensitive() && self.path.text() != "/");
    }

    fn open(self: &Rc<Self>) {
        let target = self.target.borrow();
        let Some(t) = target.as_ref().filter(|_| self.read.is_sensitive()) else {
            return;
        };
        self.reset("Reading container path…");
        self.cancel.set_visible(true);
        self.read.set_visible(false);
        let sync = t.sync.clone();
        let id = t.id.clone();
        let path = self.path.text().to_string();
        let lifetime = self.token.borrow().clone();
        let cancel = lifetime.clone();
        let job = t
            .runtime
            .spawn(async move { sync.container_files(&id, &path, cancel).await });
        let weak = Rc::downgrade(self);
        relm4::spawn_local(async move {
            let result = job.await;
            let Some(b) = weak.upgrade().filter(|_| !lifetime.is_cancelled()) else {
                return;
            };
            b.cancel.set_visible(false);
            b.read.set_visible(true);
            match result {
                Ok(Ok(contents)) => b.show(contents),
                Ok(Err(error)) => b.status.set_label(&error.safe_message),
                Err(_) => b.status.set_label("Container read interrupted."),
            }
        });
    }

    fn show(self: &Rc<Self>, contents: Contents) {
        match contents {
            Contents::Text(text) => {
                let view = gtk::TextView::builder()
                    .monospace(true)
                    .editable(false)
                    .left_margin(12)
                    .top_margin(12)
                    .build();
                view.update_property(&[gtk::accessible::Property::Label(
                    "Read-only container file",
                )]);
                view.buffer().set_enable_undo(false);
                view.buffer().set_text(&text);
                self.status.set_label(&format!(
                    "Read-only text · {} bytes · May contain secrets",
                    text.len()
                ));
                self.scroll.set_child(Some(&view));
            }
            Contents::Directory { children, partial } => {
                let list = gtk::ListBox::new();
                list.set_selection_mode(gtk::SelectionMode::None);
                list.add_css_class("boxed-list");
                self.status.set_label(if partial {
                    "Partial listing · Reached the 32 MiB or entry limit. Enter a more specific path."
                } else if children.is_empty() {
                    "Empty directory."
                } else {
                    "Read-only · Open a directory or preview a text file up to 64 KiB."
                });
                for (name, kind) in children {
                    let (description, action) = match kind {
                        Kind::Directory => ("Directory".into(), true),
                        Kind::File(size) => (format!("{size} bytes"), true),
                        Kind::Link => ("Link · unavailable".into(), false),
                        Kind::Special => ("Special file · unavailable".into(), false),
                    };
                    let row = relm4::adw::ActionRow::new();
                    row.set_title(&relm4::gtk::glib::markup_escape_text(&name));
                    row.set_title_lines(1);
                    row.set_tooltip_text(Some(&name));
                    row.add_suffix(&gtk::Label::new(Some(&description)));
                    row.set_activatable(action);
                    if action {
                        let weak = Rc::downgrade(self);
                        row.connect_activated(move |_| {
                            if let Some(b) = weak.upgrade() {
                                let path =
                                    format!("{}/{}", b.path.text().trim_end_matches('/'), name);
                                b.path.set_text(&path);
                                b.open();
                            }
                        });
                    }
                    list.append(&row);
                }
                self.scroll.set_child(Some(&list));
            }
        }
        self.scroll.vadjustment().set_value(0.);
    }
}
