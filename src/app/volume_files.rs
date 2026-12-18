use super::{App, log_export::save_private, resource_view::wrapped};
use crate::{
    docker::archive::Snapshot,
    domain::{ConnectionGeneration, VolumeSummary, VolumeView},
};
use relm4::gtk::{self, gio, prelude::*};
use std::{
    cell::RefCell,
    io::{self, Write},
    rc::Rc,
    sync::Arc,
};
use tokio_util::sync::CancellationToken;

const HELP: &str = "Read a snapshot of this volume using a temporary, stopped container. Docker mounts the volume read-only. No image is started or downloaded. Files may contain secrets. Limits: 32 MiB total, 16 MiB per file, 4,096 entries. Links are rejected.";

pub(super) struct Files {
    volume: VolumeSummary,
    generation: ConnectionGeneration,
    state: Rc<State>,
}

struct State {
    read: gtk::Button,
    cancel: gtk::Button,
    export: gtk::Button,
    file: gtk::Button,
    status: gtk::Label,
    paths: gtk::DropDown,
    preview: gtk::TextView,
    browser: gtk::Box,
    snapshot: RefCell<Option<Arc<Snapshot>>>,
    lifetime: RefCell<CancellationToken>,
}

impl Files {
    pub fn new(stack: &gtk::Stack, volume: &VolumeView, app: &App) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        stack.add_titled(&root, Some("files"), "Files");
        let state = Rc::new(State::new(&root));
        let weak = Rc::downgrade(&state);
        root.connect_unmap(move |_| {
            if let Some(s) = weak.upgrade() {
                s.clear();
            }
        });
        let generation = app.view.snapshot.generation;
        let sync = app.sync.for_generation(generation);
        let runtime = app.runtime.handle().clone();
        let source = volume.summary.clone();
        let weak = Rc::downgrade(&state);
        state.read.connect_clicked(move |_| {
            let Some(s) = weak.upgrade() else { return };
            s.clear();
            s.status.set_label("Reading snapshot…");
            s.read.set_visible(false);
            s.cancel.set_visible(true);
            let sync = sync.clone();
            let volume = source.clone();
            let cancel = s.lifetime.borrow().clone();
            let lifetime = cancel.clone();
            let job = runtime.spawn(async move { sync.volume_files(&volume, cancel).await });
            let weak = weak.clone();
            relm4::spawn_local(async move {
                let result = job.await;
                let Some(s) = weak.upgrade().filter(|_| !lifetime.is_cancelled()) else {
                    return;
                };
                s.cancel.set_visible(false);
                s.read.set_visible(true);
                match result {
                    Ok(Ok(snapshot)) => s.show(snapshot),
                    Ok(Err(error)) => s.status.set_label(&error.safe_message),
                    Err(_) => s.status.set_label("Volume read interrupted."),
                }
            });
        });
        let weak = Rc::downgrade(&state);
        state.cancel.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.clear();
            }
        });
        let weak = Rc::downgrade(&state);
        state.paths.connect_selected_notify(move |_| {
            if let Some(s) = weak.upgrade() {
                s.select();
            }
        });
        for (button, all) in [(&state.export, true), (&state.file, false)] {
            let weak = Rc::downgrade(&state);
            button.connect_clicked(move |button| {
                if let Some(window) = button.root().and_downcast::<gtk::Window>() {
                    if let Some(s) = weak.upgrade() {
                        s.save(&window, all);
                    }
                }
            });
        }
        Self {
            state,
            volume: volume.summary.clone(),
            generation,
        }
    }

    pub fn changed(&self, volume: &VolumeView, app: &App) -> bool {
        self.volume != volume.summary || self.generation != app.view.snapshot.generation
    }

    pub fn update(&self, volume: &VolumeView, app: &App) {
        let supported =
            volume.summary.driver.as_deref() == Some("local") && volume.summary.options.is_empty();
        let ready = app.can_create_volume();
        let was_ready = self.state.read.is_sensitive();
        // The helper mount itself triggers a background volume refresh.
        if app.view.snapshot.volumes.freshness == crate::domain::ResourceFreshness::Refreshing
            && matches!(
                app.view.connection,
                crate::domain::ConnectionState::Connected(_)
            )
            && !app.settings.switching()
        {
            return;
        }
        self.state.read.set_sensitive(ready && supported);
        if !ready || !supported {
            self.state.clear();
            self.state.status.set_label(if supported {
                "Connect and refresh volumes first."
            } else {
                "Only local volumes without driver options are supported."
            });
        } else if !was_ready {
            self.state.status.set_label(HELP);
        }
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        self.state.lifetime.borrow().cancel();
    }
}

impl State {
    fn new(root: &gtk::Box) -> Self {
        let read = gtk::Button::with_label("Read volume");
        let cancel = gtk::Button::with_label("Cancel");
        cancel.set_visible(false);
        let export = gtk::Button::with_label("Export .tar…");
        let file = gtk::Button::with_label("Export file…");
        let status = wrapped(HELP);
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        for button in [&read, &cancel, &export, &file] {
            bar.append(button);
        }
        root.append(&bar);
        root.append(&status);
        let browser = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let paths = gtk::DropDown::from_strings(&[]);
        paths.set_enable_search(true);
        paths.update_property(&[gtk::accessible::Property::Label("Snapshot paths")]);
        browser.append(&paths);
        let preview = gtk::TextView::builder()
            .editable(false)
            .monospace(true)
            .left_margin(10)
            .top_margin(10)
            .build();
        preview.update_property(&[gtk::accessible::Property::Label("Read-only file preview")]);
        let scroll = gtk::ScrolledWindow::builder()
            .min_content_height(220)
            .child(&preview)
            .build();
        scroll.add_css_class("workload-table");
        browser.append(&scroll);
        root.append(&browser);
        browser.set_visible(false);
        export.set_visible(false);
        file.set_visible(false);
        Self {
            read,
            cancel,
            export,
            file,
            status,
            paths,
            preview,
            browser,
            snapshot: RefCell::default(),
            lifetime: RefCell::default(),
        }
    }

    fn clear(&self) {
        self.lifetime.replace(CancellationToken::new()).cancel();
        self.snapshot.take();
        self.paths.set_model(None::<&gtk::StringList>);
        self.preview.buffer().set_text("");
        self.status.set_label(HELP);
        self.browser.set_visible(false);
        self.read.set_visible(true);
        self.cancel.set_visible(false);
        self.export.set_visible(false);
        self.file.set_visible(false);
    }

    fn show(&self, snapshot: Snapshot) {
        let model = gtk::StringList::new(&[]);
        for item in &snapshot.0 {
            if let Some(data) = &item.data {
                model.append(&format!("{} · {} bytes", item.path, data.len()));
            } else {
                model.append(&format!("{}/", item.path));
            }
        }
        let count = model.n_items();
        let status = if count == 0 {
            "Empty volume.".to_owned()
        } else {
            format!(
                "Snapshot · {count} entries. Export to a new local file only. Data may contain secrets."
            )
        };
        self.status.set_label(&status);
        let first = snapshot
            .0
            .iter()
            .position(|i| i.data.is_some())
            .and_then(|i| u32::try_from(i).ok())
            .unwrap_or_default();
        self.snapshot.replace(Some(Arc::new(snapshot)));
        self.paths.set_model(Some(&model));
        self.paths.set_selected(first);
        self.browser.set_visible(count != 0);
        self.export.set_visible(true);
        self.file.set_visible(count != 0);
        self.select();
    }

    fn selected(&self) -> Option<Arc<[u8]>> {
        self.snapshot
            .borrow()
            .as_ref()?
            .0
            .get(self.paths.selected() as usize)?
            .data
            .clone()
    }
    fn select(&self) {
        let data = self.selected();
        self.file.set_sensitive(data.is_some());
        self.preview.buffer().set_text(match data.as_deref() {
            None => "Directory",
            Some(bytes) if bytes.len() > 64 * 1024 => "Preview unavailable above 64 KiB.",
            Some(bytes) => std::str::from_utf8(bytes)
                .ok()
                .filter(|s| !s.contains('\0'))
                .unwrap_or("Binary file. Preview unavailable."),
        });
    }

    fn save(self: &Rc<Self>, window: &gtk::Window, all: bool) {
        let Some(snapshot) = self.snapshot.borrow().clone() else {
            return;
        };
        let selected = self.selected();
        let lifetime = self.lifetime.borrow().clone();
        let chooser = gtk::FileChooserNative::new(
            Some("Export to a new local file"),
            Some(window),
            gtk::FileChooserAction::Save,
            Some("Save"),
            Some("Cancel"),
        );
        chooser.set_modal(true);
        chooser.set_current_name(if all { "volume.tar" } else { "file.bin" });
        let weak = Rc::downgrade(self);
        relm4::spawn_local(async move {
            if chooser.run_future().await != gtk::ResponseType::Accept || lifetime.is_cancelled() {
                return;
            }
            let cancel = lifetime.clone();
            let result = if let Some(path) = chooser
                .file()
                .filter(gio::File::is_native)
                .and_then(|f| f.path())
            {
                gio::spawn_blocking(move || {
                    save_private(
                        &path,
                        |file| {
                            if all {
                                snapshot.export(file)
                            } else {
                                file.write_all(
                                    selected.as_deref().ok_or(io::ErrorKind::InvalidInput)?,
                                )
                            }
                        },
                        || !cancel.is_cancelled(),
                    )
                })
                .await
                .ok()
            } else {
                None
            };
            if let Some(s) = weak.upgrade().filter(|_| !lifetime.is_cancelled()) {
                s.status.set_label(match result {
                    Some(Ok(())) => "Export saved.",
                    Some(Err(e)) if e.kind() == io::ErrorKind::AlreadyExists => {
                        "File exists. Choose a new name."
                    }
                    _ => "Export failed. Check local folder permissions and free space.",
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_or_failure_cleans_private_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("export.tar");
        let error = save_private(&path, |file| file.write_all(b"sample"), || false).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        let error = save_private(
            &path,
            |file| {
                file.write_all(b"partial")?;
                Err(io::ErrorKind::PermissionDenied.into())
            },
            || true,
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }
}
