use crate::domain::{ComposeProjectName, ConnectionGeneration};
use relm4::gtk::{self, gio, glib, prelude::*};
use rustix::fs::{Mode, OFlags, open};
use std::{cell::RefCell, fs::File, io::Read, path::Path, rc::Rc};

const LIMIT: u64 = 256 * 1024;
const HELP: &str = "Select a local UTF-8 file up to 256 KiB. Project labels are never opened.";
const FAILED: &str = "Could not read the file. Check its location and permissions.";

pub(super) struct ComposeFileTab {
    scope: Option<(ConnectionGeneration, ComposeProjectName)>,
    preview: Rc<Preview>,
}

struct Preview {
    choose: gtk::Button,
    source: gtk::Label,
    status: gtk::Label,
    buffer: gtk::TextBuffer,
    pending: RefCell<Option<(gtk::FileChooserNative, glib::JoinHandle<()>)>>,
}

impl ComposeFileTab {
    pub(super) fn new(stack: &gtk::Stack) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let choose = gtk::Button::with_label("Choose File…");
        let source = gtk::Label::builder()
            .label("No local file selected")
            .hexpand(true)
            .xalign(0.)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .selectable(true)
            .build();
        toolbar.append(&gtk::Image::from_icon_name("text-x-generic-symbolic"));
        toolbar.append(&source);
        toolbar.append(&choose);
        root.append(&toolbar);
        let view = gtk::TextView::builder()
            .editable(false)
            .monospace(true)
            .left_margin(16)
            .right_margin(16)
            .top_margin(12)
            .bottom_margin(12)
            .pixels_below_lines(3)
            .build();
        view.update_property(&[gtk::accessible::Property::Label("Read-only Compose file")]);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&view)
            .vexpand(true)
            .build();
        scroll.add_css_class("workload-table");
        scroll.set_overflow(gtk::Overflow::Hidden);
        root.append(&scroll);
        let status = gtk::Label::builder()
            .label(HELP)
            .wrap(true)
            .xalign(0.)
            .build();
        root.append(&status);
        stack.add_titled(&root, Some("compose-file"), "Compose file");

        let preview = Rc::new(Preview {
            choose,
            source,
            status,
            buffer: view.buffer(),
            pending: RefCell::default(),
        });
        let weak = Rc::downgrade(&preview);
        preview.choose.connect_clicked(move |button| {
            let Some(parent) = button.root().and_downcast::<gtk::Window>() else {
                return;
            };
            if let Some(preview) = weak.upgrade() {
                preview.pick(&parent);
            }
        });
        Self {
            scope: None,
            preview,
        }
    }

    pub(super) fn bind(&mut self, generation: ConnectionGeneration, project: &ComposeProjectName) {
        if self
            .scope
            .as_ref()
            .is_none_or(|(g, p)| *g != generation || p != project)
        {
            self.clear();
            self.scope = Some((generation, project.clone()));
        }
    }

    pub(super) fn clear(&mut self) {
        if self.scope.take().is_none() {
            return;
        }
        let preview = &self.preview;
        if let Some((chooser, task)) = preview.pending.take() {
            task.abort();
            chooser.destroy();
        }
        preview.choose.set_sensitive(true);
        preview.source.set_label("No local file selected");
        preview.source.set_tooltip_text(None);
        preview.status.set_label(HELP);
        preview.buffer.set_text("");
    }
}

impl Preview {
    fn pick(self: &Rc<Self>, parent: &gtk::Window) {
        let chooser = gtk::FileChooserNative::new(
            Some("Choose a local Compose file"),
            Some(parent),
            gtk::FileChooserAction::Open,
            Some("Open"),
            Some("Cancel"),
        );
        chooser.set_modal(true);
        let weak = Rc::downgrade(self);
        let picker = chooser.clone();
        let task = glib::spawn_future_local(async move {
            let response = picker.run_future().await;
            let Some(preview) = weak.upgrade() else {
                return;
            };
            if response == gtk::ResponseType::Accept {
                preview
                    .load(
                        picker
                            .file()
                            .filter(gio::File::is_native)
                            .and_then(|f| f.path()),
                    )
                    .await;
            }
            preview.pending.take();
            preview.choose.set_sensitive(true);
        });
        self.pending.replace(Some((chooser, task)));
    }

    async fn load(&self, path: Option<std::path::PathBuf>) {
        self.buffer.set_text("");
        self.source.set_tooltip_text(None);
        let Some(path) = path else {
            self.source.set_label("No local file selected");
            self.status.set_label("Choose a local file.");
            return;
        };
        let source = format!("Local file · {}", path.display());
        self.source.set_label(&source);
        self.source.set_tooltip_text(Some(&source));
        self.status.set_label("Reading local file…");
        self.choose.set_sensitive(false);
        match gio::spawn_blocking(move || read_file(&path))
            .await
            .unwrap_or(Err(FAILED))
        {
            Ok(text) => {
                self.buffer.set_text(&text);
                self.status.set_label(&format!(
                    "Read-only · Complete snapshot · {} bytes",
                    text.len()
                ));
            }
            Err(message) => self.status.set_label(message),
        }
    }
}

fn read_file(path: &Path) -> Result<String, &'static str> {
    // Check the opened descriptor. A FIFO must not block while we check the file type.
    let flags =
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY;
    let file = File::from(open(path, flags, Mode::empty()).map_err(|_| FAILED)?);
    if !file.metadata().map_err(|_| FAILED)?.is_file() {
        return Err("Choose a regular file.");
    }
    let mut bytes = Vec::new();
    file.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| FAILED)?;
    if bytes.len() as u64 > LIMIT {
        return Err("File exceeds 256 KiB. No partial content is shown.");
    }
    String::from_utf8(bytes)
        .ok()
        .filter(|s| !s.contains('\0'))
        .ok_or("Choose a UTF-8 text file without NUL bytes.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn only_regular_files_are_read_literally() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("compose.yml");
        assert!(read_file(&path).is_err());
        assert!(read_file(dir.path()).is_err());
        let content = "include: [other.yml]\nname: ${HOME}\n# <b>λ</b>\n";
        fs::write(&path, content).unwrap();
        let link = dir.path().join("alias");
        symlink(&path, &link).unwrap();
        assert!(read_file(&link).is_err());
        assert_eq!(read_file(&path).unwrap(), content);
    }

    #[test]
    fn never_shows_partial_or_binary_text() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path();
        for bytes in [b"\x00", b"\xff"] {
            fs::write(path, bytes).unwrap();
            assert!(read_file(path).is_err());
        }
        let content = "x".repeat(256 * 1024);
        fs::write(path, &content).unwrap();
        assert_eq!(read_file(path).unwrap(), content);
        fs::write(path, content + "y").unwrap();
        assert!(read_file(path).unwrap_err().contains("256 KiB"));
    }
}
