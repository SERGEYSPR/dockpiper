use super::{App, AppMsg, ReadGeneration, image_view::wrapped};
use crate::{
    docker::registry::{RegistryReference, browse},
    domain::{GatewayError, ImageId, ResourceCategoryKind},
};
use relm4::{
    ComponentSender,
    gtk::{self, prelude::*},
};
use std::num::NonZeroU16;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Transfer {
    Pull(RegistryReference),
    Push(ImageId, RegistryReference),
}

impl Transfer {
    fn target(&self) -> &RegistryReference {
        match self {
            Self::Push(_, target) | Self::Pull(target) => target,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) enum Outcome {
    Pulled(ImageId),
    Pushed(String),
}

#[derive(Debug, Clone)]
pub(super) enum Message {
    Inspect(ImageId),
    Tab(bool),
    Browse(Option<NonZeroU16>, Option<String>),
    Listed(ReadGeneration, Result<Vec<String>, GatewayError>),
    ChoosePush(crate::domain::ConnectionGeneration, ImageId),
    Review(Transfer),
    Cancel,
    Confirm(Transfer),
    Progress(ReadGeneration, String),
    Finished(ReadGeneration, Result<Outcome, GatewayError>),
}

#[derive(Default)]
pub(super) struct Registry {
    pub active: bool,
    port: Option<NonZeroU16>,
    repository: Option<String>,
    rows: Vec<String>,
    push_source: Option<ImageId>,
    review: Option<Transfer>,
    pulled: Option<ImageId>,
    job: Option<(ReadGeneration, CancellationToken)>,
    status: String,
    pub transferring: bool,
    revision: u64,
}

impl Registry {
    fn stop(&mut self) {
        if let Some((_, cancel)) = self.job.take() {
            cancel.cancel();
        }
    }

    pub fn leave(&mut self) {
        self.active = false;
        if !self.transferring {
            self.stop();
            if self.push_source.take().is_some() {
                self.rows.clear();
                self.revision += 1;
                self.status.clear();
            }
            if self.review.take().is_some() || self.status.starts_with("Loading") {
                self.status.clear();
            }
        }
    }

    fn finish(&mut self, result: Result<Outcome, GatewayError>) {
        self.job = None;
        self.transferring = false;
        let exact = self.review.take().unwrap().target().exact();
        let was_push = self.push_source.take().is_some();
        if was_push {
            self.rows.clear();
            self.revision += 1;
        }
        self.status = match result {
            Ok(Outcome::Pushed(digest)) => {
                format!("Pushed {exact}\nVerified manifest  {digest}")
            }
            Ok(Outcome::Pulled(id)) => {
                let text = format!("Pulled {exact}\nLocal image ID  {id}");
                self.pulled = Some(id);
                text
            }
            Err(error) if was_push && error.kind != crate::domain::GatewayErrorKind::Conflict => {
                format!(
                    "{exact}\n{error}\nCheck the registry before trying again. A submitted push can leave layers or publish the tag."
                )
            }
            Err(error) => format!("{exact}\n{error}"),
        }
    }

    fn matches(&self, transfer: &Transfer) -> bool {
        match transfer {
            Transfer::Push(id, target) => {
                self.push_source.as_ref() == Some(id) && self.rows.contains(&target.exact())
            }
            Transfer::Pull(target) => {
                self.push_source.is_none()
                    && self.rows.iter().any(|tag| tag == target.tag())
                    && self
                        .port
                        .zip(self.repository.as_deref())
                        .is_some_and(|(port, name)| {
                            target.repository() == format!("127.0.0.1:{port}/{name}")
                        })
            }
        }
    }

    fn title(&self) -> String {
        if let Some(id) = &self.push_source {
            if let Some(Transfer::Push(_, target)) = &self.review {
                format!(
                    "Source image ID  {id}\nDestination  {}\nExisting registry tags are rejected. Avoid concurrent tag changes. Cancelling may leave uploaded layers or a published tag.",
                    target.exact()
                )
            } else {
                format!("Push image  {id}")
            }
        } else if let Some(Transfer::Pull(target)) = &self.review {
            if self.transferring {
                format!("Pulling {}", target.exact())
            } else {
                format!(
                    "Pull {} into local images? Existing local tags will be kept.",
                    target.exact()
                )
            }
        } else {
            self.port.map_or_else(String::new, |port| {
                format!(
                    "127.0.0.1:{port}{}",
                    self.repository
                        .as_ref()
                        .map_or_else(String::new, |r| format!("/{r}"))
                )
            })
        }
    }

    pub fn reset(&mut self) {
        self.stop();
        *self = Self::default();
    }
}

impl App {
    pub(super) fn can_write_image(&self) -> bool {
        self.can_mutate(ResourceCategoryKind::Images)
            && self.image_in_flight.is_none()
            && !self.registry.transferring
            && self.build_job.is_none()
    }

    fn start_transfer(&mut self, transfer: Transfer, sender: &ComponentSender<Self>) {
        let input = sender.input_sender().clone();
        let id = self.next_read();
        let cancel = CancellationToken::new();
        self.registry.job = Some((id, cancel.clone()));
        self.registry.transferring = true;
        self.registry.status = "Checking local tags…".into();
        let sync = self.sync.clone();
        self.runtime.spawn(async move {
            let (tx, mut rx) = tokio::sync::watch::channel(String::new());
            let result = async {
                match transfer {
                    Transfer::Pull(target) => sync
                        .pull_image(&target, tx, cancel)
                        .await
                        .map(Outcome::Pulled),
                    Transfer::Push(source, target) => sync
                        .push_image(&source, &target, tx, cancel)
                        .await
                        .map(Outcome::Pushed),
                }
            };
            tokio::pin!(result);
            let result = loop {
                tokio::select! {
                    result = &mut result => break result,
                    changed = rx.changed() => {
                        if changed.is_err() { break result.await; }
                        let update = Message::Progress(id, rx.borrow_and_update().clone());
                        let _ = input.send(AppMsg::Registry(update));
                    }
                }
            };
            let _ = input.send(AppMsg::Registry(Message::Finished(id, result)));
        });
    }

    fn choose_push(&mut self, id: ImageId) {
        if !self.can_write_image() {
            return;
        }
        let Some(image) = self
            .view
            .snapshot
            .images
            .values
            .iter()
            .find(|img| img.id == id)
        else {
            return;
        };
        let state = &mut self.registry;
        state.stop();
        state.active = true;
        state.port = None;
        state.repository = None;
        state.pulled = None;
        state.review = None;
        state.rows = image
            .repository_tags
            .iter()
            .filter(|s| RegistryReference::from_local_tag(s).is_some())
            .cloned()
            .collect();
        state.status = if state.rows.is_empty() {
            "First use Local → Tag… to add a name like 127.0.0.1:5000/team/app:v1.".into()
        } else {
            "Choose one local tag to review.".into()
        };
        state.push_source = Some(id);
        state.revision += 1;
    }

    pub(super) fn registry_message(&mut self, msg: Message, sender: &ComponentSender<Self>) {
        let input = sender.input_sender().clone();
        if self.view.remote() {
            return;
        }
        let current = self.registry.job.as_ref().map(|(id, _)| *id);
        let state = &mut self.registry;
        match msg {
            Message::Inspect(id) if state.pulled.as_ref() == Some(&id) => {
                self.begin_image_inspection(id, sender);
            }
            Message::ChoosePush(generation, id)
                if generation == self.view.snapshot.generation && !state.active =>
            {
                self.choose_push(id);
            }
            Message::Tab(true) => state.active = true,
            Message::Tab(false) => state.leave(),
            Message::Browse(port, repository)
                if state.active && !state.transferring && state.push_source.is_none() =>
            {
                state.stop();
                state.port = port;
                state.repository.clone_from(&repository);
                state.rows.clear();
                state.review = None;
                state.pulled = None;
                state.revision += 1;
                let Some(port) = port else {
                    state.status = "Enter a port from 1 to 65535.".into();
                    return;
                };
                state.status = "Loading registry…".into();
                let id = self.next_read();
                let cancel = CancellationToken::new();
                self.registry.job = Some((id, cancel.clone()));
                self.runtime.spawn(async move {
                    tokio::select! {
                        () = cancel.cancelled() => (),
                        result = browse(port, repository.as_deref()) => {
                            let _ = input.send(AppMsg::Registry(Message::Listed(id, result)));
                        }
                    }
                });
            }
            Message::Listed(id, result) if current == Some(id) => {
                state.job = None;
                state.revision += 1;
                state.status = match result {
                    Ok(rows) => {
                        state.rows = rows;
                        if state.repository.is_some() {
                            format!("Tags ({})", state.rows.len())
                        } else {
                            format!("Repositories ({})", state.rows.len())
                        }
                    }
                    Err(error) => error.to_string(),
                }
            }
            Message::Review(target)
                if state.active
                    && current.is_none()
                    && state.review.is_none()
                    && state.matches(&target) =>
            {
                state.review = Some(target);
                state.pulled = None;
                state.status.clear();
            }
            Message::Cancel => {
                if state.transferring {
                    if let Some((_, token)) = &state.job {
                        token.cancel();
                    }
                    state.status = "Cancelling transfer…".into();
                } else if state.push_source.is_some() {
                    state.leave();
                } else {
                    state.stop();
                    state.review = None;
                    state.status = "Cancelled.".into();
                }
            }
            Message::Confirm(target)
                if state.active && current.is_none() && state.review.as_ref() == Some(&target) =>
            {
                if !self.can_write_image() {
                    return;
                }
                self.start_transfer(target, sender);
            }
            Message::Progress(id, status) if current == Some(id) => state.status = status,
            Message::Finished(id, result) if current == Some(id) => {
                state.finish(result);
            }
            _ => (),
        }
    }
}

pub(super) struct RegistryView {
    pub stack: gtk::Stack,
    pub tabs: gtk::Box,
    controls: gtk::Box,
    rows: gtk::Box,
    status: gtk::Label,
    heading: gtk::Label,
    actions: gtk::Box,
    cancel: gtk::Button,
    confirm: gtk::Button,
    open: gtk::Button,
    revision: Option<(crate::domain::ConnectionGeneration, u64)>,
    review: Option<Transfer>,
    pulled: Option<ImageId>,
}

fn action(label: &str, msg: Message, sender: &ComponentSender<App>) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    let input = sender.input_sender().clone();
    button.connect_clicked(move |_| {
        let _ = input.send(AppMsg::Registry(msg.clone()));
    });
    button
}

impl RegistryView {
    pub fn new(local: &gtk::ScrolledWindow, sender: &ComponentSender<App>) -> Self {
        let stack = gtk::Stack::new();
        stack.add_titled(local, Some("local"), "Local");
        let switcher = gtk::StackSwitcher::new();
        switcher.set_stack(Some(&stack));
        switcher.remove_css_class("linked");
        let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tabs.add_css_class("page-tabs");
        tabs.append(&switcher);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        root.set_valign(gtk::Align::Start);
        root.add_css_class("image-details-card");
        let title = wrapped("Loopback registry");
        title.add_css_class("title-3");
        root.append(&title);
        root.append(&wrapped("Use a trusted local Distribution v2 registry with anonymous HTTP access. The desktop and Engine must share the same loopback address."));
        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        controls.append(&wrapped("127.0.0.1 :"));
        let port = gtk::Entry::new();
        port.set_input_purpose(gtk::InputPurpose::Digits);
        port.set_max_length(5);
        port.set_width_chars(6);
        port.set_text("5000");
        port.update_property(&[gtk::accessible::Property::Label("Registry port")]);
        controls.append(&port);
        let browse_button = gtk::Button::with_label("Browse repositories");
        let input = sender.input_sender().clone();
        browse_button.connect_clicked(move |_| {
            let _ = input.send(AppMsg::Registry(Message::Browse(
                port.text().parse().ok(),
                None,
            )));
        });
        controls.append(&browse_button);
        root.append(&controls);
        let heading = wrapped("");
        heading.add_css_class("heading");
        root.append(&heading);
        let status = wrapped("");
        root.append(&status);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let cancel = action("Cancel", Message::Cancel, sender);
        actions.append(&cancel);
        root.append(&actions);
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 4);
        root.append(&rows);
        let page = gtk::ScrolledWindow::builder()
            .child(&root)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        stack.add_titled(&page, Some("registry"), "Registry");
        let input = sender.input_sender().clone();
        stack.connect_visible_child_name_notify(move |stack| {
            let _ = input.send(AppMsg::Registry(Message::Tab(
                stack.visible_child_name().as_deref() == Some("registry"),
            )));
        });
        Self {
            stack,
            tabs,
            controls,
            rows,
            status,
            heading,
            actions,
            cancel,
            confirm: gtk::Button::new(),
            open: gtk::Button::new(),
            revision: None,
            review: None,
            pulled: None,
        }
    }

    pub fn update(&mut self, app: &App, sender: &ComponentSender<App>) {
        let s = &app.registry;
        if !s.active {
            self.stack.set_visible_child_name("local");
            return;
        }
        self.stack.set_visible_child_name("registry");
        self.controls.set_visible(s.push_source.is_none());
        self.controls
            .set_sensitive(s.job.is_none() && s.review.is_none());
        self.status.set_label(&s.status);
        self.status.set_visible(!s.status.is_empty());
        self.actions.set_visible(
            s.job.is_some() || s.review.is_some() || s.push_source.is_some() || s.pulled.is_some(),
        );
        self.cancel
            .set_visible(s.job.is_some() || s.review.is_some() || s.push_source.is_some());
        self.rows.set_visible(s.review.is_none());
        let title = s.title();
        self.heading.set_label(&title);
        self.heading.set_visible(!title.is_empty());
        if self.review != s.review {
            if self.review.is_some() {
                self.actions.remove(&self.confirm);
            }
            self.review.clone_from(&s.review);
            if let Some(target) = &s.review {
                let label = match target {
                    Transfer::Pull(_) => "Pull image",
                    Transfer::Push(_, _) => "Push image",
                };
                self.confirm = action(label, Message::Confirm(target.clone()), sender);
                self.confirm.add_css_class("suggested-action");
                self.actions.append(&self.confirm);
                self.cancel.grab_focus();
            }
        }
        self.confirm.set_visible(!s.transferring);
        self.confirm.set_sensitive(app.can_write_image());
        if self.pulled != s.pulled {
            if self.pulled.is_some() {
                self.actions.remove(&self.open);
            }
            self.pulled.clone_from(&s.pulled);
            if let Some(id) = &s.pulled {
                self.open = action("Inspect local image", Message::Inspect(id.clone()), sender);
                self.actions.append(&self.open);
            }
        }
        let revision = Some((app.view.snapshot.generation, s.revision));
        if self.revision == revision {
            return;
        }
        self.revision = revision;
        while let Some(row) = self.rows.first_child() {
            self.rows.remove(&row);
        }
        for item in &s.rows {
            let (msg, label) = if let Some(source) = &s.push_source {
                let Some(target) = RegistryReference::from_local_tag(item) else {
                    continue;
                };
                (
                    Message::Review(Transfer::Push(source.clone(), target)),
                    format!("Review push to {item}…"),
                )
            } else if let Some(port) = s.port {
                if let Some(name) = &s.repository {
                    let Ok(target) = RegistryReference::new(port, name, item) else {
                        continue;
                    };
                    (
                        Message::Review(Transfer::Pull(target)),
                        format!("Review tag {item}…"),
                    )
                } else {
                    (
                        Message::Browse(Some(port), Some(item.clone())),
                        format!("Show tags for {item}"),
                    )
                }
            } else {
                continue;
            };
            let row = action(&label, msg, sender);
            if let Some(text) = row.child().and_downcast::<gtk::Label>() {
                text.set_wrap(true);
                text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
                text.set_xalign(0.);
            }
            self.rows.append(&row);
        }
    }
}
