mod tree;

use super::{App, log_export::save_private, resource_view::wrapped};
use crate::{
    docker::volume_files::{Entry, Kind, Operation, Request, Response},
    domain::{ConnectionGeneration, VolumeSummary, VolumeView},
};
use relm4::gtk::{self, gio, prelude::*};
use std::{cell::RefCell, io, path::Path, rc::Rc};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

const HELP: &str = "Browse this volume using a temporary, read-only reader. No network access or image pull. Files may contain secrets.";
const READY: &str = "Read-only · Folders load on demand. Files may contain secrets.";

const HINT: &str = "Double-click or press Enter to preview text files up to 64 KiB.";

fn scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let scroll = gtk::ScrolledWindow::builder()
        .min_content_height(166)
        .vexpand(true)
        .child(child)
        .build();
    scroll.add_css_class("workload-table");
    scroll
}

pub(super) struct Files {
    volume: VolumeSummary,
    generation: ConnectionGeneration,
    state: Rc<State>,
}

struct State {
    read: gtk::Button,
    cancel: gtk::Button,
    file: gtk::Button,
    status: gtk::Label,
    search: gtk::SearchEntry,
    selection: gtk::SingleSelection,
    tree: gtk::ColumnView,
    hint: gtk::Label,
    path: gtk::Label,
    preview: gtk::TextView,
    browser: gtk::Stack,
    root: gio::ListStore,
    files: gio::ListStore,
    model: gtk::TreeListModel,
    requests: RefCell<Option<mpsc::Sender<Request>>>,
    lifetime: RefCell<CancellationToken>,
}

impl Files {
    pub fn new(stack: &gtk::Stack, volume: &VolumeView, app: &App) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        stack.add_titled(&root, Some("files"), "Files");
        let state = State::new(&root);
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
            if s.requests.borrow().is_some() {
                s.refresh();
                return;
            }
            s.clear();
            let (requests, receiver) = mpsc::channel(1);
            s.requests.replace(Some(requests));
            let sync = sync.clone();
            let volume = source.clone();
            let cancel = s.lifetime.borrow().clone();
            let lifetime = cancel.clone();
            let job =
                runtime.spawn(async move { sync.volume_files(&volume, receiver, cancel).await });
            s.refresh();
            let weak = weak.clone();
            relm4::spawn_local(async move {
                let result = job.await;
                let Some(s) = weak.upgrade().filter(|_| !lifetime.is_cancelled()) else {
                    return;
                };
                s.clear();
                match result {
                    Ok(Err(error)) => s.status.set_label(&error.safe_message),
                    _ => s.status.set_label("Volume reader closed."),
                }
            });
        });
        let weak = Rc::downgrade(&state);
        state.cancel.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.clear();
            }
        });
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
    fn new(root: &gtk::Box) -> Rc<Self> {
        let read = gtk::Button::with_label("Read volume");
        let cancel = gtk::Button::with_label("Cancel");
        cancel.set_visible(false);
        let file = gtk::Button::with_label("Download file…");
        let status = wrapped(HELP);
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        for button in [&read, &cancel, &file] {
            bar.append(button);
        }
        root.append(&bar);
        root.append(&status);
        let browser = gtk::Stack::new();
        browser.set_vexpand(true);
        let listing = gtk::Box::new(gtk::Orientation::Vertical, 8);
        browser.add_named(&listing, Some("tree"));
        let search = gtk::SearchEntry::builder()
            .placeholder_text("Search loaded files")
            .build();
        search.update_property(&[gtk::accessible::Property::Label("Search loaded files")]);
        listing.append(&search);
        let hint = wrapped("");
        hint.add_css_class("workload-secondary");
        listing.append(&hint);
        let selection = gtk::SingleSelection::builder()
            .autoselect(false)
            .can_unselect(true)
            .build();
        let tree = gtk::ColumnView::new(Some(selection.clone()));
        listing.append(&scroll(&tree));

        let reader = gtk::Box::new(gtk::Orientation::Vertical, 8);
        browser.add_named(&reader, Some("preview"));
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let back = gtk::Button::with_label("Back to files");
        header.append(&back);
        let path = gtk::Label::new(None);
        path.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        path.set_selectable(true);
        path.add_css_class("heading");
        header.append(&path);
        reader.append(&header);
        let preview = gtk::TextView::builder()
            .editable(false)
            .monospace(true)
            .left_margin(10)
            .top_margin(10)
            .build();
        preview.update_property(&[gtk::accessible::Property::Label("Read-only file preview")]);
        preview.buffer().set_enable_undo(false);
        reader.append(&scroll(&preview));
        root.append(&browser);
        browser.set_visible(false);
        file.set_visible(false);
        let root = tree::store();
        let state = Rc::new(Self {
            read,
            cancel,
            file,
            status,
            search,
            selection,
            tree,
            hint,
            path,
            preview,
            browser,
            model: tree::model(&root),
            root,
            files: tree::store(),
            requests: RefCell::default(),
            lifetime: RefCell::default(),
        });
        tree::configure(&state.tree, Rc::downgrade(&state));
        state.connect_browser(&back);
        state
    }

    fn connect_browser(self: &Rc<Self>, back: &gtk::Button) {
        let weak = Rc::downgrade(self);
        self.file.connect_clicked(move |button| {
            if let Some(window) = button.root().and_downcast::<gtk::Window>()
                && let Some(s) = weak.upgrade()
            {
                s.save(&window);
            }
        });
        let weak = Rc::downgrade(self);
        self.search.connect_search_changed(move |_| {
            if let Some(s) = weak.upgrade() {
                s.filter();
            }
        });
        let weak = Rc::downgrade(self);
        self.selection.connect_selected_item_notify(move |_| {
            if let Some(s) = weak.upgrade() {
                s.file.set_sensitive(s.selected().is_some());
                s.hint.set_label(HINT);
            }
        });
        let weak = Rc::downgrade(self);
        self.tree.connect_activate(move |_, position| {
            if let Some(s) = weak.upgrade() {
                s.activate(position);
            }
        });
        let weak = Rc::downgrade(self);
        back.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.close_preview();
                s.tree.grab_focus();
            }
        });
    }

    fn close_preview(&self) {
        self.browser.set_visible_child_name("tree");
        self.preview.buffer().set_text("");
        self.path.set_label("");
        self.path.set_tooltip_text(None);
    }

    fn clear(&self) {
        self.lifetime.replace(CancellationToken::new()).cancel();
        self.requests.take();
        self.reset_tree();
        self.read.set_label("Read volume");
        self.read.set_visible(true);
        self.cancel.set_visible(false);
        self.status.set_label(HELP);
    }

    fn reset_tree(&self) {
        self.selection.set_model(None::<&gtk::TreeListModel>);
        self.root.remove_all();
        self.files.remove_all();
        self.search.set_text("");
        self.close_preview();
        self.browser.set_visible(false);
        self.file.set_visible(false);
    }

    fn busy(&self, message: Option<&str>) {
        let ready = message.is_none();
        self.status.set_label(message.unwrap_or(READY));
        self.read.set_visible(ready);
        self.cancel.set_visible(true);
        self.cancel
            .set_label(if ready { "Close reader" } else { "Cancel" });
        self.tree.set_sensitive(ready);
        self.search.set_sensitive(ready);
        self.file.set_sensitive(ready && self.selected().is_some());
    }

    fn refresh(self: &Rc<Self>) {
        self.reset_tree();
        self.read.set_label("Refresh files");
        self.selection.set_model(Some(&self.model));
        self.load(String::new(), Some(self.root.clone()));
    }

    fn expand(self: &Rc<Self>, row: &gtk::TreeListRow) {
        if let Some(folder) = tree::folder(row)
            && folder.n_items() == 0
            && let Some(item) = tree::entry(row)
        {
            self.load(item.path, Some(folder));
        }
    }

    fn load(self: &Rc<Self>, path: String, folder: Option<gio::ListStore>) {
        let (reply, result) = oneshot::channel();
        let Some(sender) = self.requests.borrow().clone() else {
            return;
        };
        let operation = if folder.is_some() {
            Operation::List
        } else {
            Operation::Preview
        };
        if sender
            .try_send(Request {
                path: path.clone(),
                operation,
                reply,
            })
            .is_err()
        {
            self.status
                .set_label("Reader busy or closing. Try again shortly.");
            return;
        }
        self.busy(Some(if folder.is_some() {
            "Reading folder…"
        } else {
            "Reading file…"
        }));
        let lifetime = self.lifetime.borrow().clone();
        let weak = Rc::downgrade(self);
        relm4::spawn_local(async move {
            let Ok(response) = result.await else { return };
            let Some(s) = weak.upgrade().filter(|_| !lifetime.is_cancelled()) else {
                return;
            };
            s.busy(None);
            s.show(&path, folder, response);
        });
    }

    fn show(&self, path: &str, folder: Option<gio::ListStore>, response: Response) {
        match response {
            Response::Directory { entries, partial } => {
                let Some(folder) = folder else { return };
                let empty = entries.is_empty();
                tree::populate(&folder, &self.files, entries);
                if path.is_empty() {
                    self.browser.set_visible(!empty);
                    self.file.set_visible(!empty);
                }
                self.hint.set_label(HINT);
                if partial {
                    self.status.set_label("Partial listing. Some names were unavailable or the folder exceeds 50,000 entries.");
                } else if empty {
                    self.status.set_label(if path.is_empty() {
                        "Empty volume."
                    } else {
                        "Empty folder."
                    });
                }
            }
            Response::Text(text) => {
                self.path.set_label(path);
                self.path.set_tooltip_text(Some(path));
                let buffer = self.preview.buffer();
                buffer.set_text(&text);
                buffer.place_cursor(&buffer.start_iter());
                self.browser.set_visible_child_name("preview");
                self.preview.grab_focus();
            }
            Response::Binary => self
                .hint
                .set_label("Binary file. Only UTF-8 text can be previewed."),
            Response::TooLarge => self.hint.set_label("Preview unavailable above 64 KiB."),
            Response::Unavailable => self
                .status
                .set_label("Cannot open this path. Check permissions or refresh files."),
            Response::Downloaded => self.status.set_label("File downloaded."),
        }
    }

    fn filter(&self) {
        if self.requests.borrow().is_none() {
            return;
        }
        let query = self.search.text();
        let model = if query.is_empty() {
            self.model.clone()
        } else {
            tree::search(&self.files, &query)
        };
        self.selection.set_model(Some(&model));
        self.hint.set_label(if model.n_items() == 0 {
            "No matching files in loaded folders."
        } else {
            HINT
        });
    }

    fn selected(&self) -> Option<Entry> {
        let row = self
            .selection
            .selected_item()
            .and_downcast::<gtk::TreeListRow>()?;
        tree::entry(&row).filter(|e| e.kind == Kind::File)
    }

    fn activate(self: &Rc<Self>, position: u32) {
        let Some(row) = self
            .selection
            .item(position)
            .and_downcast::<gtk::TreeListRow>()
        else {
            return;
        };
        self.selection.set_selected(position);
        let Some(item) = tree::entry(&row) else {
            return;
        };
        match item.kind {
            Kind::Directory => row.set_expanded(!row.is_expanded()),
            Kind::File => self.load(item.path, None),
            Kind::Other => self
                .hint
                .set_label("Links and special files cannot be opened."),
        }
    }

    fn save(self: &Rc<Self>, window: &gtk::Window) {
        let (Some(item), Some(sender)) = (self.selected(), self.requests.borrow().clone()) else {
            return;
        };
        let lifetime = self.lifetime.borrow().clone();
        let chooser = gtk::FileDialog::builder()
            .title("Download to a new local file")
            .modal(true)
            .initial_name(item.path.rsplit('/').next().unwrap_or("file"))
            .build();
        let destination = chooser.save_future(Some(window));
        let weak = Rc::downgrade(self);
        relm4::spawn_local(async move {
            let Ok(file) = destination.await else { return };
            let Some(s) = weak.upgrade().filter(|_| !lifetime.is_cancelled()) else {
                return;
            };
            let Some(path) = file.path().filter(|_| file.is_native()) else {
                s.status.set_label("Choose a local file.");
                return;
            };
            s.busy(Some("Downloading file…"));
            let cancel = lifetime.clone();
            let result =
                gio::spawn_blocking(move || download(&path, item.path, &sender, &cancel)).await;
            if !lifetime.is_cancelled() {
                s.busy(None);
                s.status.set_label(match result {
                    Ok(Ok(())) => "File downloaded.",
                    Ok(Err(e)) if e.kind() == io::ErrorKind::AlreadyExists => {
                        "File exists. Choose a new name."
                    }
                    _ => {
                        "Download failed. Check source and destination permissions and free space."
                    }
                });
            }
        });
    }
}

fn download(
    destination: &Path,
    path: String,
    sender: &mpsc::Sender<Request>,
    cancel: &CancellationToken,
) -> io::Result<()> {
    // Avoid streaming a large file into a doomed transfer. save_private
    // also checks at commit time in case the destination appeared later.
    match destination.symlink_metadata() {
        Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    save_private(
        destination,
        |file| {
            let (reply, result) = oneshot::channel();
            let operation = Operation::Download(tokio::fs::File::from_std(file.try_clone()?));
            sender
                .try_send(Request {
                    path,
                    operation,
                    reply,
                })
                .map_err(|_| io::ErrorKind::Interrupted)?;
            match result.blocking_recv() {
                Ok(Response::Downloaded) => Ok(()),
                _ => Err(io::ErrorKind::Interrupted.into()),
            }
        },
        || !cancel.is_cancelled(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[gtk::test]
    #[ignore = "requires a display (run with xvfb-run)"]
    fn search_and_selection_keep_the_path_when_parent_is_collapsed() {
        relm4::adw::init().unwrap();
        let state = State::new(&gtk::Box::new(gtk::Orientation::Vertical, 0));
        let item = |path: &str, kind| Entry {
            path: path.into(),
            kind,
            mode: 0o600,
            modified: 0,
            size: 12,
        };
        let (sender, mut requests) = mpsc::channel(1);
        state.requests.replace(Some(sender));
        state.selection.set_model(Some(&state.model));
        let listing = |entries| Response::Directory {
            entries,
            partial: false,
        };
        state.show(
            "",
            Some(state.root.clone()),
            listing(vec![
                item("folder", Kind::Directory),
                item("notes", Kind::File),
                item("pipe", Kind::Other),
            ]),
        );
        let row = state.model.row(0).unwrap();
        row.set_expanded(true);
        state.show(
            "folder",
            tree::folder(&row),
            listing(vec![item("folder/notes", Kind::File)]),
        );
        state.selection.set_selected(1);
        assert_eq!(state.selected().unwrap().path, "folder/notes");
        assert!(requests.try_recv().is_err());
        row.set_expanded(false);
        state.selection.set_selected(2);
        assert!(!state.file.is_sensitive());
        state.search.set_text("FOLDER/notes");
        state.filter();
        assert_eq!(state.selection.n_items(), 1);
        state.activate(0);
        let request = requests.try_recv().unwrap();
        assert!(matches!(request.operation, Operation::Preview));
        assert_eq!(request.path, "folder/notes");
        state.show(&request.path, None, Response::Text("nested".into()));
        assert_eq!(state.path.label(), "folder/notes");
        state.clear();
        assert_eq!(state.preview.buffer().char_count(), 0);
        assert_eq!(state.selection.n_items(), 0);
        assert_eq!(state.files.n_items(), 0);
    }

    #[test]
    fn existing_destination_never_requests_file_contents() {
        let target = tempfile::NamedTempFile::new().unwrap();
        let (sender, mut requests) = mpsc::channel(1);
        let result = download(
            target.path(),
            "data".into(),
            &sender,
            &CancellationToken::new(),
        );
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn cancel_or_failure_cleans_private_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.bin");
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
