use super::{App, AppMsg, log_console::output_view, resource_view::wrapped};
use crate::{
    docker::build::{Output, Request},
    domain::{
        ConnectionGeneration, GatewayError, GatewayErrorKind, ImageId,
        builds::{Attempt, Outcome},
    },
};
use relm4::{
    ComponentSender,
    gtk::{self, gio, glib, prelude::*},
};
use tokio_util::sync::CancellationToken;

pub(super) enum Message {
    Start(ConnectionGeneration, Request),
    Cancel(Attempt),
    Output(Attempt, Vec<Output>),
    Done(Attempt, Result<ImageId, GatewayError>),
}

impl std::fmt::Debug for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Build update")
    }
}

impl App {
    pub(super) fn build_message(&mut self, message: Message, sender: &ComponentSender<Self>) {
        match message {
            Message::Start(generation, request) => {
                if generation != self.view.snapshot.generation || !self.can_write_image() {
                    self.build_notice =
                        "Build skipped. Check the connection and review inputs again.".into();
                    return;
                }
                self.build_notice.clear();
                let id = self.build_history.begin(
                    generation,
                    request.tag().into(),
                    request.platform().into(),
                );
                self.builds.query.clear();
                self.builds.selected = Some(id);
                let cancel = CancellationToken::new();
                self.build_job = Some((id, cancel.clone()));
                let sync = self.sync.clone();
                let input = sender.input_sender().clone();
                self.runtime.spawn(async move {
                    let (tx, mut rx) = tokio::sync::mpsc::channel(128);
                    let result = sync.build_image(request, tx, cancel);
                    tokio::pin!(result);
                    let mut batch = Vec::new();
                    let mut tick = tokio::time::interval(std::time::Duration::from_millis(100));
                    let flush = |batch: &mut Vec<Output>| {
                        if !batch.is_empty() {
                            let update = Message::Output(id, std::mem::take(batch));
                            let _ = input.send(AppMsg::Build(update));
                        }
                    };
                    let done = loop {
                        tokio::select! {
                            result = &mut result => break result,
                            count = rx.recv_many(&mut batch, 128) => {
                                if count == 0 {
                                    flush(&mut batch);
                                    break result.await;
                                }
                                // Deliver step boundaries promptly even during quiet steps.
                                if batch.iter().rev().take(count).any(|event| matches!(event, Output::Text(text) if text.starts_with("Step "))) {
                                    flush(&mut batch);
                                }
                            },
                            _ = tick.tick(), if !batch.is_empty() => flush(&mut batch),
                        }
                    };
                    while let Ok(event) = rx.try_recv() {
                        batch.push(event);
                    }
                    flush(&mut batch);
                    let _ = input.send(AppMsg::Build(Message::Done(id, done)));
                });
            }
            Message::Cancel(id) => {
                if let Some((_, token)) =
                    self.build_job.as_ref().filter(|(active, _)| *active == id)
                {
                    token.cancel();
                }
            }
            Message::Output(id, chunks) => {
                for chunk in chunks {
                    match chunk {
                        Output::Text(chunk) => self.build_history.push(id, &chunk),
                        Output::Truncated => self.build_history.truncate(id),
                    }
                }
            }
            Message::Done(id, result) => {
                if self
                    .build_job
                    .as_ref()
                    .is_none_or(|(active, _)| *active != id)
                {
                    return;
                }
                self.build_job = None;
                let outcome = match result {
                    Ok(image) => Outcome::Success(image),
                    Err(error) => {
                        self.build_history.push(id, &format!("\n{error}"));
                        match error.kind {
                            GatewayErrorKind::Cancelled => Outcome::Canceled,
                            GatewayErrorKind::InvalidRequest => Outcome::Failed,
                            _ => Outcome::Unavailable,
                        }
                    }
                };
                self.build_history.finish(id, outcome);
            }
        }
    }
}

fn entry(panel: &gtk::Box, label: &str, example: &str) -> gtk::Entry {
    let entry = gtk::Entry::builder()
        .placeholder_text(example)
        .max_length(4096)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(label)]);
    panel.append(&wrapped(label));
    panel.append(&entry);
    entry
}

pub(super) fn button(
    app: &App,
    sender: &ComponentSender<App>,
    previous: Option<&str>,
) -> gtk::Button {
    let button = gtk::Button::with_label(if previous.is_some() {
        "Rebuild…"
    } else {
        "New build…"
    });
    let generation = app.view.snapshot.generation;
    let platform = match &app.view.connection {
        crate::domain::ConnectionState::Connected(info)
            if info.operating_system.as_deref() == Some("linux") =>
        {
            info.architecture
                .as_ref()
                .map(|arch| format!("linux/{arch}"))
        }
        _ => None,
    };
    button.set_sensitive(platform.is_some() && app.can_write_image());
    let tag = previous.map(str::to_owned);
    let input = sender.input_sender().clone();
    button.connect_clicked(move |button| {
        let Some(window) = button.root().and_downcast::<gtk::Window>() else {
            return;
        };
        let Some(platform) = platform.clone() else {
            return;
        };
        let tag = tag.clone();
        let input = input.clone();
        glib::spawn_future_local(async move {
            if let Some(request) = edit(&window, tag.as_deref(), &platform).await {
                let _ = input.send(AppMsg::Build(Message::Start(generation, request)));
            }
        });
    });
    button
}

async fn edit(parent: &gtk::Window, previous: Option<&str>, platform: &str) -> Option<Request> {
    use gtk::ResponseType::{Accept, Cancel};
    let dialog = gtk::Dialog::builder()
        .title(if previous.is_some() {
            "Rebuild image"
        } else {
            "New build"
        })
        .modal(true)
        .transient_for(parent)
        .destroy_with_parent(true)
        .default_width(550)
        .build();
    let panel = dialog.content_area();
    panel.set_spacing(8);
    panel.set_margin_top(14);
    panel.set_margin_bottom(14);
    panel.set_margin_start(20);
    panel.set_margin_end(20);
    let tag = entry(&panel, "Local image tag", "demo:dev");
    if let Some(previous) = previous {
        tag.set_text(previous);
    }
    let folder = entry(&panel, "Local context folder", "/absolute/path/to/context");
    let files = entry(
        &panel,
        "Extra files (optional, comma-separated)",
        "src/main.rs, Cargo.toml",
    );
    panel.append(&wrapped(&format!("Engine classic builder   ·   {platform}\nOnly Dockerfile and listed files are sent. Up to 127 extra files, 16 MiB total. Ignore rules apply. Omit secrets and hidden files.")));
    let error = wrapped("");
    error.add_css_class("error");
    panel.append(&error);
    dialog.add_button("Cancel", Cancel);
    dialog
        .add_button("Review files", Accept)
        .add_css_class("suggested-action");
    loop {
        if dialog.run_future().await != Accept {
            dialog.close();
            return None;
        }
        dialog.hide();
        let values = (
            folder.text().to_string(),
            files.text().to_string(),
            tag.text().to_string(),
            platform.to_owned(),
        );
        let prepared = gio::spawn_blocking(move || {
            Request::prepare(&values.0, &values.1, &values.2, &values.3)
        })
        .await;
        match prepared.unwrap_or(Err("Context preparation failed.")) {
            Ok((request, review)) => {
                let check = gtk::Dialog::builder()
                    .title("Review build")
                    .modal(true)
                    .transient_for(parent)
                    .destroy_with_parent(true)
                    .default_width(560)
                    .build();
                let body = check.content_area();
                body.set_spacing(12);
                body.set_margin_top(16);
                body.set_margin_bottom(16);
                body.set_margin_start(18);
                body.set_margin_end(18);
                body.append(&wrapped("This may replace the local tag. Build only trusted content. The Engine can download base images or ADD URLs. RUN has no network. Output and layers may expose secrets."));
                let text = output_view("Reviewed build files");
                text.buffer().set_text(&review);
                text.set_wrap_mode(gtk::WrapMode::WordChar);
                body.append(
                    &gtk::ScrolledWindow::builder()
                        .child(&text)
                        .min_content_height(260)
                        .vexpand(true)
                        .build(),
                );
                check.add_button("Back", Cancel).grab_focus();
                check
                    .add_button("Start build", Accept)
                    .add_css_class("suggested-action");
                let response = check.run_future().await;
                check.close();
                if response == Accept {
                    dialog.close();
                    return Some(request);
                }
                error.set_label("");
            }
            Err(reason) => error.set_label(reason),
        }
    }
}
