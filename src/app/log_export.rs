use relm4::{adw, adw::prelude::*, gtk};
use std::{
    cell::RefCell,
    io::{self, Write},
    path::Path,
    rc::Rc,
};

pub(super) struct LogExport {
    pub button: gtk::Button,
    source: Rc<RefCell<String>>,
}

impl LogExport {
    pub fn new(buffer: &gtk::TextBuffer, footer: &gtk::Label, search: &gtk::SearchEntry) -> Self {
        let button = gtk::Button::with_label("Export…");
        button.set_tooltip_text(Some("Save all matching log records to a new local file"));
        button.set_sensitive(false);
        button.set_valign(gtk::Align::Center);
        let source = Rc::new(RefCell::new(String::new()));
        let target = source.clone();
        let buffer = buffer.clone();
        let footer = footer.clone();
        button.connect_clicked(move |button| {
            let Some(parent) = button.root().and_downcast::<gtk::Window>() else {
                return;
            };
            // Freeze the exact projection before opening either dialog. The
            // stream can continue, evict rows or disconnect during review.
            let snapshot = visible_text(&buffer);
            if snapshot.is_empty() {
                return;
            }
            let body = format!(
                "{}\n{}\n\nSave all matching records as displayed, including rows outside the viewport. Text highlighting does not limit export. Initial history is limited to 500 lines per source.\n\nLogs may contain secrets. Choose a new local file and share it carefully.",
                target.borrow(), footer.label()
            );
            let dialog = adw::MessageDialog::new(Some(&parent), Some("Export log snapshot?"), Some(&body));
            dialog.add_responses(&[("cancel", "Cancel"), ("save", "Choose File…")]);
            dialog.set_default_response(Some("cancel"));
            dialog.set_close_response("cancel");
            dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
            let snapshot = RefCell::new(Some(snapshot));
            dialog.connect_response(None, move |_, response| {
                if let Some(text) = snapshot.take().filter(|_| response == "save") {
                    relm4::spawn_local(choose_file(parent.clone(), text));
                }
            });
            dialog.present();
        });
        // The project search is debounced. Never export the previous filter
        // while the new query is still waiting for its first render.
        let pending = button.downgrade();
        search.connect_changed(move |_| {
            if let Some(button) = pending.upgrade() {
                button.set_sensitive(false);
            }
        });
        Self { button, source }
    }

    pub fn set_source(&self, source: String) {
        self.source.replace(source);
    }
}

pub(super) fn visible_text(buffer: &gtk::TextBuffer) -> String {
    buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), false)
        .to_string()
}

async fn choose_file(parent: gtk::Window, text: String) {
    let chooser = gtk::FileChooserNative::new(
        Some("Export logs to a new file"),
        Some(&parent),
        gtk::FileChooserAction::Save,
        Some("Save"),
        Some("Cancel"),
    );
    chooser.set_modal(true);
    chooser.set_current_name("logs.txt");
    if chooser.run_future().await != gtk::ResponseType::Accept {
        return;
    }
    let (heading, detail) = if let Some(path) = chooser.file().and_then(|f| f.path()) {
        match gtk::gio::spawn_blocking(move || write_new(&path, text.as_bytes())).await {
            Ok(Ok(())) => ("Logs exported", "The selected snapshot was saved."),
            Ok(Err(error)) if error.kind() == io::ErrorKind::AlreadyExists => (
                "File already exists",
                "The existing file is unchanged. Export again with a new filename.",
            ),
            _ => (
                "Could not export logs",
                "Check folder permissions and available disk space.",
            ),
        }
    } else {
        ("Could not export logs", "Choose a local file.")
    };
    let dialog = adw::MessageDialog::new(Some(&parent), Some(heading), Some(detail));
    dialog.add_response("close", "Close");
    dialog.set_close_response("close");
    dialog.present();
}

fn write_new(path: &Path, text: &[u8]) -> io::Result<()> {
    save_private(path, |file| file.write_all(text), || true)
}

pub(super) fn save_private(
    path: &Path,
    write: impl FnOnce(&mut std::fs::File) -> io::Result<()>,
    commit: impl FnOnce() -> bool,
) -> io::Result<()> {
    // A private sibling keeps partial data out of the destination. The final
    // no-clobber operation also protects against a race after the chooser.
    let mut file =
        tempfile::NamedTempFile::new_in(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    write(file.as_file_mut())?;
    file.as_file().sync_all()?;
    if !commit() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    file.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };

    #[test]
    fn new_private_file_rejects_replacement_and_symlinks_without_leftovers() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("logs.txt");
        write_new(&path, b"snapshot").unwrap();
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        let link = folder.path().join("link");
        symlink(&path, &link).unwrap();
        for dest in [&path, &link] {
            assert_eq!(
                write_new(dest, b"changed").unwrap_err().kind(),
                io::ErrorKind::AlreadyExists
            );
        }
        assert_eq!(fs::read(path).unwrap(), b"snapshot");
        assert_eq!(folder.path().read_dir().unwrap().count(), 2);
    }

    #[test]
    fn denied_destination_returns_an_error() {
        assert!(write_new(Path::new("/proc/self/log-export.txt"), b"sample").is_err());
    }
}
