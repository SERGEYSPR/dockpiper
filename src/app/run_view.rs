use super::{App, AppMsg, Destination, MainPage, Notice, Target, image_view::wrapped};
use crate::domain::{
    ConnectionGeneration, ContainerId, GatewayError, ImageId, InventorySnapshot,
    ResourceCategoryKind,
    run::{
        MountDraft, MountKind, PortDraft, Protocol, RunDraft, RunField, RunNetwork, RunOutcome,
        RunRequest,
    },
};
use relm4::{
    ComponentSender,
    gtk::{self, prelude::*},
};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
pub(super) enum State {
    #[default]
    Editing,
    Pending,
    CreateFailed(GatewayError),
    StartFailed(ContainerId, GatewayError),
}

impl App {
    pub(super) fn submit_run(&mut self, request: RunRequest, sender: &ComponentSender<Self>) {
        if !matches!(self.destination, Destination::Run(_)) {
            return;
        }
        let allowed = match (&self.run, &request) {
            (State::Editing | State::CreateFailed(_), RunRequest::Create(run)) => {
                self.can_mutate(ResourceCategoryKind::Images)
                    && run.draft().validate(&self.view.snapshot).is_ok()
            }
            (State::StartFailed(created, _), RunRequest::RetryStart(id)) => {
                id == created && self.can_mutate(ResourceCategoryKind::Containers)
            }
            _ => false,
        };
        if !allowed {
            return;
        }
        self.run = State::Pending;
        let sync = self.sync.clone();
        let generation = self.view.snapshot.generation;
        let input = sender.input_sender().clone();
        self.runtime.spawn(async move {
            let result = sync.run_container(request).await;
            let _ = input.send(AppMsg::RunFinished(generation, result));
        });
    }

    pub(super) fn finish_run(&mut self, result: RunOutcome, sender: &ComponentSender<Self>) {
        let visible = matches!(self.destination, Destination::Run(_));
        self.run = State::Editing;
        let notice = match result {
            RunOutcome::Started(id) => {
                if visible {
                    self.show_list(MainPage::Containers);
                    self.containers.selected = Some(id.clone());
                }
                Notice::started(&id)
            }
            RunOutcome::CreateFailed(error) => {
                if visible {
                    self.run = State::CreateFailed(error);
                    return;
                }
                Notice::error(Target::Global, "Could not create container".into(), &error)
            }
            RunOutcome::StartFailed { id, error } => {
                if visible {
                    self.run = State::StartFailed(id, error);
                    return;
                }
                Notice::error(
                    Target::Global,
                    format!("Created {id} but start failed"),
                    &error,
                )
            }
        };
        self.feedback.push(notice, sender);
    }
}

type Input = relm4::Sender<AppMsg>;

pub(super) struct RunView {
    pub root: gtk::ScrolledWindow,
    generation: ConnectionGeneration,
    image: gtk::DropDown,
    images: Vec<ImageId>,
    name: gtk::Entry,
    ports: Rows<PortDraft>,
    mounts: Rows<MountDraft>,
    environment: Rows<(String, String)>,
    network: gtk::DropDown,
    networks: Vec<RunNetwork>,
    arguments: Rows<String>,
    directory: gtk::Entry,
    read_only: gtk::CheckButton,
    preview: gtk::Label,
    section: gtk::Box,
    error: gtk::Label,
    fields: gtk::Box,
    submit: gtk::Button,
    cancel: gtk::Button,
    request: Rc<RefCell<Option<RunRequest>>>,
}

impl RunView {
    #[allow(clippy::too_many_lines)]
    pub fn new(
        snapshot: &InventorySnapshot,
        selected: Option<&ImageId>,
        sender: &ComponentSender<App>,
    ) -> Self {
        let input = sender.input_sender();
        let body = gtk::Box::new(gtk::Orientation::Vertical, 24);
        body.add_css_class("run-form");
        let title = gtk::Label::new(Some("Run container"));
        title.add_css_class("containers-page-title");
        title.set_xalign(0.);
        body.append(&title);

        let identity = gtk::Box::new(gtk::Orientation::Horizontal, 18);
        identity.set_homogeneous(true);
        let (images, labels): (Vec<_>, Vec<_>) = snapshot
            .images
            .values
            .iter()
            .map(|im| {
                let id = im.id.as_str().trim_start_matches("sha256:");
                let short = id.get(..12).unwrap_or(id);
                let label = im
                    .repository_tags
                    .first()
                    .map_or_else(|| short.to_owned(), |tag| format!("{tag}  ·  {short}"));
                (im.id.clone(), label)
            })
            .unzip();
        let image = choice(
            &identity,
            "Image",
            &labels.iter().map(String::as_str).collect::<Vec<_>>(),
            input,
        );
        image.set_enable_search(true);
        image.set_selected(
            images
                .iter()
                .position(|id| Some(id) == selected)
                .and_then(|i| u32::try_from(i).ok())
                .unwrap_or(gtk::INVALID_LIST_POSITION),
        );
        let name = entry(&identity, "Container name", "Example: preview", input);
        let fields = gtk::Box::new(gtk::Orientation::Vertical, 24);
        body.append(&fields);
        fields.append(&identity);

        let stack = gtk::Stack::new();
        stack.set_vhomogeneous(false);
        let tabs = gtk::StackSwitcher::new();
        tabs.set_stack(Some(&stack));
        tabs.remove_css_class("linked");
        tabs.set_halign(gtk::Align::Start);
        tabs.add_css_class("resource-tabs");
        fields.append(&tabs);
        fields.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        fields.append(&stack);
        let page = |title: &str| {
            let area = gtk::Box::new(gtk::Orientation::Vertical, 12);
            stack.add_titled(&area, Some(title), title);
            area
        };
        let ports = Rows::new(&page("Ports"), "port", input, port);
        let mounts_page = page("Mounts");
        mounts_page.append(&wrapped(
            "Bind sources are paths on the Engine host. For SSH connections, enter a remote path.",
        ));
        let mounts = Rows::new(&mounts_page, "mount", input, mount);
        let environment = Rows::new(&page("Environment"), "variable", input, variable);

        let mut networks = vec![RunNetwork::Bridge, RunNetwork::None];
        let mut network_labels = vec!["Default bridge", "None"];
        for net in &snapshot.networks.values {
            if net.driver.as_deref() == Some("bridge") && net.name != "bridge" {
                networks.push(RunNetwork::Custom(net.id.clone()));
                network_labels.push(&net.name);
            }
        }
        let network = choice(&page("Network"), "Network", &network_labels, input);
        let advanced = page("Advanced");
        let directory = entry(&advanced, "Working directory", "Image default", input);
        let read_only = check(&advanced, "Read-only root filesystem", input);
        let arguments = Rows::new(&advanced, "command argument", input, |row, input| {
            let arg = entry(row, "Literal argument", "One argument per row", input);
            move || arg.text().to_string()
        });

        let error = wrapped("");
        error.set_selectable(false);
        error.set_accessible_role(gtk::AccessibleRole::Alert);
        error.add_css_class("run-error");
        error.set_max_width_chars(1);
        body.append(&error);

        let section = gtk::Box::new(gtk::Orientation::Vertical, 14);
        let heading = gtk::Label::new(Some("Command preview"));
        heading.set_xalign(0.);
        heading.add_css_class("title-2");
        section.append(&heading);
        let command = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        command.add_css_class("run-preview");
        let preview = wrapped("");
        preview.set_hexpand(true);
        preview.set_max_width_chars(1);
        command.append(&preview);
        let copy = gtk::Button::from_icon_name("edit-copy-symbolic");
        copy.set_tooltip_text(Some("Copy redacted command preview"));
        copy.add_css_class("flat");
        copy.set_valign(gtk::Align::Center);
        let label = preview.clone();
        copy.connect_clicked(move |button| button.clipboard().set_text(&label.text()));
        command.append(&copy);
        section.append(&command);
        body.append(&section);

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        actions.set_halign(gtk::Align::End);
        let cancel = gtk::Button::with_label("Cancel");
        let back = input.clone();
        cancel.connect_clicked(move |_| {
            let _ = back.send(AppMsg::Back);
        });
        actions.append(&cancel);
        let submit = gtk::Button::with_label("Run container");
        submit.add_css_class("suggested-action");
        submit.set_sensitive(false);
        let request = Rc::new(RefCell::new(None));
        let next = request.clone();
        let input = input.clone();
        submit.connect_clicked(move |button| {
            if let Some(request) = next.borrow_mut().take() {
                button.set_sensitive(false);
                let _ = input.send(AppMsg::SubmitRun(request));
            }
        });
        actions.append(&submit);
        body.append(&actions);
        let root = gtk::ScrolledWindow::builder().child(&body).build();
        Self {
            root,
            generation: snapshot.generation,
            image,
            images,
            name,
            ports,
            mounts,
            environment,
            network,
            networks,
            arguments,
            directory,
            read_only,
            preview,
            section,
            error,
            fields,
            submit,
            cancel,
            request,
        }
    }

    pub fn focus(&self) {
        if self.image.selected() == gtk::INVALID_LIST_POSITION {
            self.image.grab_focus();
        } else {
            self.name.grab_focus();
        }
    }

    fn draft(&self) -> RunDraft {
        RunDraft {
            generation: self.generation,
            image_id: self.images.get(self.image.selected() as usize).cloned(),
            name: self.name.text().to_string(),
            ports: self.ports.read(),
            mounts: self.mounts.read(),
            environment: self.environment.read(),
            network: self.networks[self.network.selected() as usize].clone(),
            command: self.arguments.read(),
            working_dir: self.directory.text().to_string(),
            read_only_root: self.read_only.is_active(),
        }
    }

    pub fn update(&self, app: &App) {
        self.request.take();
        self.fields
            .set_sensitive(matches!(app.run, State::Editing | State::CreateFailed(_)));
        self.cancel
            .set_sensitive(!matches!(app.run, State::Pending));
        match &app.run {
            State::Pending => {
                self.submit.set_label("Running…");
                self.submit.set_sensitive(false);
                self.error.set_visible(false);
                return;
            }
            State::StartFailed(id, error) => {
                self.cancel.set_label("Close");
                self.submit.set_label("Retry start");
                self.submit
                    .set_sensitive(app.can_mutate(ResourceCategoryKind::Containers));
                self.request
                    .replace(Some(RunRequest::RetryStart(id.clone())));
                self.error.set_label(&format!(
                    "Created {id} but start failed. {error} Retry starts only this container."
                ));
                self.error.set_visible(true);
                return;
            }
            State::Editing | State::CreateFailed(_) => {}
        }
        let snapshot = &app.view.snapshot;
        self.submit.set_label("Run container");
        let draft = self.draft();
        self.image
            .set_tooltip_text(draft.image_id.as_ref().map(ImageId::as_str));
        let result = draft.validate(snapshot);
        self.submit
            .set_sensitive(result.is_ok() && app.can_mutate(ResourceCategoryKind::Images));
        self.section.set_visible(result.is_ok());
        self.error.set_visible(result.is_err());
        let (label, text) = match result {
            Ok(valid) => {
                let preview = valid.preview();
                self.request
                    .replace(Some(RunRequest::Create(Box::new(valid))));
                if let State::CreateFailed(error) = &app.run {
                    self.error
                        .set_label(&format!("Could not create container. {error}"));
                    self.error.set_visible(true);
                }
                (&self.preview, preview)
            }
            Err(error) => {
                let field = match error.field {
                    RunField::Image => "Image".into(),
                    RunField::Name => "Container name".into(),
                    RunField::Port(i) => format!("Ports · row {}", i + 1),
                    RunField::Mount(i) => format!("Mounts · row {}", i + 1),
                    RunField::Environment(i) => format!("Environment · row {}", i + 1),
                    RunField::Network => "Network".into(),
                    RunField::Advanced => "Advanced".into(),
                };
                (&self.error, format!("{field} — {}", error.message))
            }
        };
        if label.text() != text {
            label.set_label(&text);
        }
    }
}

fn field(parent: &gtk::Box, title: &str, widget: &impl IsA<gtk::Widget>) {
    let area = gtk::Box::new(gtk::Orientation::Vertical, 10);
    area.set_hexpand(true);
    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.);
    label.add_css_class("heading");
    area.append(&label);
    widget
        .as_ref()
        .update_property(&[gtk::accessible::Property::Label(title)]);
    area.append(widget);
    parent.append(&area);
}

fn entry(parent: &gtk::Box, title: &str, placeholder: &str, input: &Input) -> gtk::Entry {
    let entry = gtk::Entry::builder()
        .placeholder_text(placeholder)
        .width_chars(6)
        .build();
    let input = input.clone();
    entry.connect_changed(move |_| {
        let _ = input.send(AppMsg::RunChanged);
    });
    field(parent, title, &entry);
    entry
}

fn choice(parent: &gtk::Box, title: &str, options: &[&str], input: &Input) -> gtk::DropDown {
    let choice = gtk::DropDown::from_strings(options);
    let input = input.clone();
    choice.connect_selected_notify(move |_| {
        let _ = input.send(AppMsg::RunChanged);
    });
    field(parent, title, &choice);
    choice
}

fn check(parent: &gtk::Box, title: &str, input: &Input) -> gtk::CheckButton {
    let check = gtk::CheckButton::with_label(title);
    let input = input.clone();
    check.connect_toggled(move |_| {
        let _ = input.send(AppMsg::RunChanged);
    });
    check.set_valign(gtk::Align::End);
    parent.append(&check);
    check
}

type Readers<T> = Rc<RefCell<Vec<(gtk::Box, Box<dyn Fn() -> T>)>>>;
struct Rows<T>(Readers<T>);

impl<T: 'static> Rows<T> {
    fn new<F: Fn() -> T + 'static>(
        parent: &gtk::Box,
        noun: &'static str,
        input: &Input,
        make: impl Fn(&gtk::Box, &Input) -> F + 'static,
    ) -> Self {
        let readers: Readers<T> = Rc::default();
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 10);
        parent.append(&rows);
        let add = gtk::Button::new();
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        content.append(&gtk::Image::from_icon_name("list-add-symbolic"));
        content.append(&gtk::Label::new(Some(&format!("Add {noun}"))));
        add.set_child(Some(&content));
        add.set_tooltip_text(Some(&format!("Add {noun}")));
        add.update_property(&[gtk::accessible::Property::Label(&format!("Add {noun}"))]);
        add.add_css_class("flat");
        add.add_css_class("app-mark");
        add.set_halign(gtk::Align::Start);
        parent.append(&add);
        let list = readers.clone();
        let input = input.clone();
        add.connect_clicked(move |add| {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
            let read = make(&row, &input);
            let remove = gtk::Button::from_icon_name("user-trash-symbolic");
            remove.set_valign(gtk::Align::End);
            remove.set_tooltip_text(Some(&format!("Remove {noun}")));
            row.append(&remove);
            rows.append(&row);
            list.borrow_mut().push((row.clone(), Box::new(read)));
            let list = Rc::downgrade(&list);
            let add = add.downgrade();
            let changed = input.clone();
            remove.connect_clicked(move |button| {
                if let (Some(list), Some(row), Some(add)) = (
                    list.upgrade(),
                    button.parent().and_downcast::<gtk::Box>(),
                    add.upgrade(),
                ) {
                    list.borrow_mut().retain(|(item, _)| item != &row);
                    if let Some(parent) = row.parent().and_downcast::<gtk::Box>() {
                        parent.remove(&row);
                    }
                    add.grab_focus();
                    let _ = changed.send(AppMsg::RunChanged);
                }
            });
            row.child_focus(gtk::DirectionType::TabForward);
            let _ = input.send(AppMsg::RunChanged);
        });
        Self(readers)
    }

    fn read(&self) -> Vec<T> {
        self.0.borrow().iter().map(|(_, read)| read()).collect()
    }
}

fn port(row: &gtk::Box, input: &Input) -> impl Fn() -> PortDraft + use<> {
    let ip = entry(row, "Host IP", "", input);
    ip.set_text("127.0.0.1");
    let host = entry(row, "Host port", "", input);
    let container = entry(row, "Container port", "", input);
    let protocol = choice(row, "Protocol", &["TCP", "UDP"], input);
    move || PortDraft {
        host_ip: ip.text().to_string(),
        host_port: host.text().to_string(),
        container_port: container.text().to_string(),
        protocol: if protocol.selected() == 0 {
            Protocol::Tcp
        } else {
            Protocol::Udp
        },
    }
}

fn mount(row: &gtk::Box, input: &Input) -> impl Fn() -> MountDraft + use<> {
    let kind = choice(row, "Type", &["Bind", "Volume"], input);
    let source = entry(row, "Source", "Engine path or volume name", input);
    let target = entry(row, "Container path", "/data", input);
    let read_only = check(row, "Read only", input);
    move || MountDraft {
        kind: if kind.selected() == 0 {
            MountKind::Bind
        } else {
            MountKind::Volume
        },
        source: source.text().to_string(),
        target: target.text().to_string(),
        read_only: read_only.is_active(),
    }
}

fn variable(row: &gtk::Box, input: &Input) -> impl Fn() -> (String, String) + use<> {
    let key = entry(row, "Variable name", "APP_KEY", input);
    let value = entry(row, "Value", "", input);
    value.set_visibility(false);
    move || (key.text().to_string(), value.text().to_string())
}
