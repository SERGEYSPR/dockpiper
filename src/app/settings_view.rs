use super::{App, AppMsg};
use crate::{
    docker::{Appearance, Preferences, terminal::Shell},
    domain::{
        ConnectionGeneration, ConnectionState, EndpointSource, GatewayError, GatewayErrorKind,
        SshProfile,
    },
    sync::InventoryView,
};
use relm4::gtk::prelude::*;
use relm4::{ComponentSender, gtk, prelude::*};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Operation {
    Test,
    Save,
    Connect,
}

#[derive(Debug)]
pub(super) enum Message {
    SelectProfile(usize),
    RemoteField(usize, String),
    Path(String),
    Auto(bool),
    Preview(Appearance),
    Shell(Shell),
    PreferencesSaved(bool),
    Reset,
    Cancel,
    Start(Operation),
    Tested(u64, Result<String, GatewayError>),
    Applied(Result<ConnectionGeneration, GatewayError>),
}

pub(super) struct Settings {
    pub saved: Preferences,
    draft: Preferences,
    pub paused: bool,
    needs_repair: bool,
    operation: Option<Operation>,
    test_id: u64,
    testing: Option<tokio::task::AbortHandle>,
    verified: Option<SshProfile>,
    pub activated: ConnectionGeneration,
    result: String,
}

impl Settings {
    pub fn load() -> Self {
        let (saved, result) = match Preferences::path().map(|p| Preferences::load(&p)) {
            Some(Ok(prefs)) => (prefs, String::new()),
            _ => (
                Preferences {
                    auto_connect: false,
                    ..Preferences::default()
                },
                "Could not read settings. Review and save the connection before use.".into(),
            ),
        };
        Self {
            paused: !saved.auto_connect,
            needs_repair: !result.is_empty(),
            draft: saved.clone(),
            saved,
            result,
            operation: None,
            test_id: 0,
            testing: None,
            verified: None,
            activated: ConnectionGeneration::default(),
        }
    }

    fn preferences_saved(&mut self, ok: bool) {
        self.operation = None;
        if ok {
            self.saved.appearance = self.draft.appearance;
            self.saved.shell = self.draft.shell;
            self.result = "Preferences saved.".into();
        } else {
            self.result =
                "Could not save preferences. Check the settings file and try again.".into();
        }
    }

    fn can_save(&self) -> bool {
        (self.needs_repair || self.saved != self.draft)
            && (self.preferences_only()
                || self.draft.selected_ssh.is_none()
                || self.verified.as_ref() == self.draft.selected_profile())
    }

    fn preferences_only(&self) -> bool {
        (self.draft.appearance != self.saved.appearance || self.draft.shell != self.saved.shell)
            && !self.needs_repair
            && self.draft.profiles == self.saved.profiles
            && self.draft.selected_ssh == self.saved.selected_ssh
            && self.draft.socket == self.saved.socket
            && self.draft.auto_connect == self.saved.auto_connect
    }

    pub fn switching(&self) -> bool {
        matches!(self.operation, Some(Operation::Save | Operation::Connect))
    }
}

impl App {
    fn settings_blocked(&self) -> bool {
        !self.in_flight.is_empty()
            || self.image_in_flight.is_some()
            || self.registry.transferring
            || self.build_job.is_some()
            || matches!(self.run, super::run_view::State::Pending)
            || self.network_linking
            || self.network_creating
            || self.volume_in_flight.is_some()
            || !self.project_deleting.is_empty()
            || self.confirmation_pending()
    }

    fn start_settings_operation(&mut self, op: Operation, sender: &ComponentSender<Self>) {
        let blocked = self.settings_blocked();
        let state = &mut self.settings;
        if state.operation.is_some()
            || (op != Operation::Test && blocked)
            || (op == Operation::Save && !state.can_save())
            || (op == Operation::Connect && (state.needs_repair || state.saved != state.draft))
        {
            return;
        }
        let mut path = None;
        if op == Operation::Save {
            path = Preferences::path();
            let Some(file) = path.as_ref() else {
                state.result = "No user configuration directory available.".into();
                return;
            };
            if state.preferences_only() {
                // A personal preference change must work offline and leave a paused Engine paused.
                let file = file.clone();
                let appearance = state.draft.appearance;
                let shell = state.draft.shell;
                let input = sender.input_sender().clone();
                state.operation = Some(op);
                state.result = "Saving preferences…".into();
                self.runtime.spawn_blocking(move || {
                    let ok = Preferences::load(&file)
                        .and_then(|mut prefs| {
                            prefs.appearance = appearance;
                            prefs.shell = shell;
                            prefs.save(&file)
                        })
                        .is_ok();
                    let _ = input.send(AppMsg::Settings(Message::PreferencesSaved(ok)));
                });
                return;
            }
        }
        let prefs = if op == Operation::Connect {
            state.saved.clone()
        } else {
            state.draft.clone()
        };
        state.operation = Some(op);
        state.result = match op {
            Operation::Test => "Testing connection…",
            Operation::Save => "Validating and saving…",
            Operation::Connect => "Connecting…",
        }
        .into();
        let input = sender.input_sender().clone();
        let sync = self.sync.clone();
        state.test_id += 1;
        let id = state.test_id;
        let job = self.runtime.spawn(async move {
            let response = if op == Operation::Test {
                Message::Tested(
                    id,
                    sync.test_endpoint(&prefs.endpoint()).await.map(|info| {
                        format!(
                            "Test successful. Docker {} · API {}",
                            info.engine_version, info.api_version
                        )
                    }),
                )
            } else {
                Message::Applied(sync.apply_endpoint(prefs, path).await)
            };
            let _ = input.send(AppMsg::Settings(response));
        });
        if op == Operation::Test {
            state.verified = None;
            state.testing = Some(job.abort_handle());
        }
    }

    pub(super) fn update_settings(&mut self, message: Message, sender: &ComponentSender<Self>) {
        let state = &mut self.settings;
        if state.switching()
            && !matches!(message, Message::Applied(_) | Message::PreferencesSaved(_))
        {
            return;
        }
        match message {
            Message::Tested(id, result) => {
                if id == state.test_id && state.operation == Some(Operation::Test) {
                    state.operation = None;
                    state.testing = None;
                    if result.is_ok() {
                        state.verified = state.draft.selected_profile().cloned();
                    }
                    state.result = result.unwrap_or_else(|e| format!("Test failed. {e}"));
                }
            }
            Message::PreferencesSaved(ok) => {
                state.preferences_saved(ok);
            }
            Message::Applied(result) => {
                match result {
                    Ok(generation) => {
                        state.activated = generation;
                        state.paused = false;
                        if state.operation == Some(Operation::Save) {
                            state.saved = state.draft.clone();
                            state.needs_repair = false;
                            state.result = "Settings saved.".into();
                        } else {
                            state.result = "Connection established.".into();
                        }
                    }
                    Err(e) => state.result = format!("Connection unchanged. {e}"),
                }
                state.operation = None;
            }
            Message::Start(op) => self.start_settings_operation(op, sender),
            edit => {
                if let Some(task) = state.testing.take() {
                    task.abort();
                }
                if !matches!(
                    edit,
                    Message::Auto(_) | Message::Preview(_) | Message::Shell(_)
                ) {
                    state.verified = None;
                }
                state.result.clear();
                state.operation = None;
                match edit {
                    Message::SelectProfile(index) => {
                        state.draft.socket.clone_from(&state.saved.socket);
                        state.draft.profiles.clone_from(&state.saved.profiles);
                        state.draft.selected_ssh = index.checked_sub(1);
                        if index > state.saved.profiles.len() {
                            state.draft.profiles.push(SshProfile::default());
                        }
                        state.draft.auto_connect = state.draft.selected_ssh
                            == state.saved.selected_ssh
                            && state.saved.auto_connect;
                    }
                    Message::RemoteField(field, value) => {
                        if let Some(profile) = state
                            .draft
                            .selected_ssh
                            .and_then(|id| state.draft.profiles.get_mut(id))
                        {
                            match field {
                                0 => profile.host = value,
                                1 => profile.port = value,
                                2 => profile.user = value,
                                _ => profile.socket = value,
                            }
                        }
                    }
                    Message::Path(value) => state.draft.socket = Some(value.into()),
                    Message::Auto(value) => state.draft.auto_connect = value,
                    Message::Shell(shell) => state.draft.shell = shell,
                    Message::Preview(appearance) => {
                        state.draft.appearance = appearance;
                        super::style::apply(appearance);
                    }
                    Message::Cancel => {
                        state.draft = state.saved.clone();
                        super::style::apply(state.saved.appearance);
                    }
                    Message::Reset => {
                        state.draft.socket = None;
                        if state.saved.socket.is_some() || state.needs_repair {
                            state.result = "Save changes to restore automatic discovery.".into();
                        }
                    }
                    _ => unreachable!(),
                }
            }
        }
    }
}

pub(super) struct SettingsView {
    pub(super) actions: gtk::Box,
    shell: gtk::DropDown,
    themes: [(Appearance, gtk::CheckButton); 3],
    name: gtk::Label,
    picker: gtk::DropDown,
    choices: gtk::StringList,
    local_path: gtk::Label,
    remote: gtk::Grid,
    fields: [gtk::Entry; 4],
    entry: gtk::Entry,
    auto: gtk::Switch,
    test: gtk::Button,
    reset: gtk::Button,
    save: gtk::Button,
    cancel: gtk::Button,
    result: gtk::Label,
    updating: std::rc::Rc<std::cell::Cell<bool>>,
    root: gtk::Box,
    state: gtk::Label,
    source: gtk::Label,
    socket: gtk::Label,
    engine: gtk::Label,
    api: gtk::Label,
    recovery: gtk::Label,
    retry: gtk::Button,
}

fn source(view: &InventoryView) -> &'static str {
    match view.source {
        Some(EndpointSource::Ssh) => "SSH · strict host verification",
        Some(EndpointSource::Configured) => "Configured socket",
        Some(EndpointSource::Environment) => "Environment · DOCKER_HOST",
        Some(EndpointSource::Rootless) => "Rootless discovery · XDG_RUNTIME_DIR",
        Some(EndpointSource::System) => "System default",
        None => "Discovering…",
    }
}

fn socket(view: &InventoryView) -> String {
    view.endpoint.as_ref().map_or_else(
        || "Unavailable".into(),
        |endpoint| endpoint.socket_path().display().to_string(),
    )
}

fn recovery(view: &InventoryView) -> String {
    let (ConnectionState::Disconnected(error)
    | ConnectionState::Reconnecting {
        last_error: error, ..
    }) = &view.connection
    else {
        return String::new();
    };
    if view.remote() && error.kind != GatewayErrorKind::Cancelled {
        return "Check the SSH host key, agent and remote Docker socket. Retry or select another profile.".into();
    }
    let next = match error.kind {
        GatewayErrorKind::Cancelled => return error.to_string(),
        GatewayErrorKind::InvalidRequest | GatewayErrorKind::UnsupportedEndpoint
            if view.endpoint.is_none() =>
        {
            match view.source {
                Some(EndpointSource::Environment) => {
                    "Set DOCKER_HOST to unix:///path/to/docker.sock or unset it, then restart the app."
                }
                _ => "Check the local socket setting and restart the app.",
            }
        }
        GatewayErrorKind::SocketMissing => {
            "Check the socket path and start the local Engine, then retry."
        }
        GatewayErrorKind::PermissionDenied => {
            "Check whether your account has access to this socket or use your own rootless Engine."
        }
        GatewayErrorKind::IncompatibleApi => {
            "Check the Engine version and update the app or Engine to use compatible Docker APIs."
        }
        _ => "Check that Docker is running and responding on this socket, then retry.",
    };
    format!("{} {next}", error.safe_message)
}

pub(super) fn summary(view: &InventoryView) -> String {
    let mut text = format!(
        "{}\n{}",
        source(view),
        super::connection_text(&view.connection)
    );
    if !matches!(view.connection, ConnectionState::Connected(_)) {
        if let Some(endpoint) = &view.endpoint {
            text.push('\n');
            text.push_str(&endpoint.display());
        }
    }
    text
}

fn label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .build()
}

fn appearance_page(
    stack: &gtk::Stack,
    sender: &ComponentSender<App>,
    updating: &std::rc::Rc<std::cell::Cell<bool>>,
) -> [(Appearance, gtk::CheckButton); 3] {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 16);
    stack.add_titled(&page, Some("appearance"), "Appearance");
    let heading = label("Color scheme");
    heading.add_css_class("title-2");
    page.append(&heading);
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("workload-table");
    card.add_css_class("theme-choices");
    page.append(&card);
    let mut group = None;
    let choices = [
        (
            Appearance::System,
            "System",
            "Follow the desktop’s light or dark preference.",
        ),
        (
            Appearance::Light,
            "Light",
            "Use light backgrounds and dark text.",
        ),
        (
            Appearance::Dark,
            "Dark",
            "Use dark backgrounds and light text.",
        ),
    ]
    .map(|(scheme, name, description)| {
        let choice = gtk::CheckButton::new();
        if let Some(first) = &group {
            choice.set_group(Some(first));
            card.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        } else {
            group = Some(choice.clone());
        }
        let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
        content.set_margin_start(12);
        let title = label(name);
        title.add_css_class("heading");
        content.append(&title);
        let detail = label(description);
        detail.add_css_class("workload-secondary");
        content.append(&detail);
        choice.set_child(Some(&content));
        choice.update_property(&[
            gtk::accessible::Property::Label(name),
            gtk::accessible::Property::Description(description),
        ]);
        let input = sender.input_sender().clone();
        let guard = updating.clone();
        choice.connect_toggled(move |item| {
            if item.is_active() && !guard.get() {
                let _ = input.send(AppMsg::Settings(Message::Preview(scheme)));
            }
        });
        card.append(&choice);
        (scheme, choice)
    });
    let note = label(
        "Preview changes across all workspaces. Cancel restores your saved settings. System high contrast always applies.",
    );
    note.add_css_class("workload-secondary");
    page.append(&note);
    choices
}

impl SettingsView {
    #[allow(clippy::too_many_lines)]
    pub(super) fn new(sender: &ComponentSender<App>) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 18);
        let heading = label("Docker Engine connections");
        heading.add_css_class("title-2");
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        actions.set_hexpand(true);
        actions.set_halign(gtk::Align::End);
        actions.set_valign(gtk::Align::Center);
        let button = |title, message: fn() -> Message| {
            let item = gtk::Button::with_label(title);
            let input = sender.input_sender().clone();
            item.connect_clicked(move |_| {
                let _ = input.send(AppMsg::Settings(message()));
            });
            item
        };
        let save = button("Save changes", || Message::Start(Operation::Save));
        save.add_css_class("suggested-action");
        let cancel = button("Cancel", || Message::Cancel);
        actions.append(&cancel);
        actions.append(&save);
        let stack = gtk::Stack::new();
        stack.set_vhomogeneous(false);
        let switcher = gtk::StackSwitcher::new();
        switcher.set_stack(Some(&stack));
        switcher.remove_css_class("linked");
        let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tabs.add_css_class("page-tabs");
        tabs.append(&switcher);
        root.append(&tabs);
        let connections = gtk::Box::new(gtk::Orientation::Vertical, 16);
        stack.add_titled(&connections, Some("connections"), "Connections");
        root.append(&stack);
        connections.append(&heading);
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("workload-table");
        connections.append(&card);
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 20);
        header.add_css_class("project-row");
        let icon = gtk::Image::from_icon_name("drive-harddisk-symbolic");
        icon.set_pixel_size(22);
        icon.set_margin_all(18);
        icon.set_margin_end(0);
        header.append(&icon);
        let name = gtk::Label::new(Some("Local Engine"));
        name.add_css_class("title-3");
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        name.set_max_width_chars(40);
        header.append(&name);
        let state = gtk::Label::new(None);
        header.append(&state);
        card.append(&header);
        let grid = gtk::Grid::builder()
            .column_spacing(40)
            .row_spacing(9)
            .build();
        grid.set_margin_all(20);
        card.append(&grid);
        let field = |key, index| {
            let value = label("");
            value.set_selectable(true);
            value.set_hexpand(true);
            value.set_max_width_chars(55);
            let name = label(key);
            name.set_valign(gtk::Align::Start);
            name.add_css_class("dim-label");
            grid.attach(&name, 0, index, 1, 1);
            grid.attach(&value, 1, index, 1, 1);
            value
        };
        let source = field("Connection source", 0);
        let socket = field("Unix socket", 1);
        socket.add_css_class("monospace");
        let engine = field("Engine version", 2);
        let api = field("Engine API version", 3);
        let updating = std::rc::Rc::new(std::cell::Cell::new(false));
        let entry = gtk::Entry::builder()
            .hexpand(true)
            .placeholder_text("Automatic discovery")
            .build();
        let auto = gtk::Switch::builder().halign(gtk::Align::Start).build();
        let field = |title, control: &gtk::Widget, index| {
            let name = label(title);
            name.set_mnemonic_widget(Some(control));
            grid.attach(&name, 0, index, 1, 1);
            grid.attach(control, 1, index, 1, 1);
            name
        };
        let choices = gtk::StringList::new(&[]);
        let picker = gtk::DropDown::new(Some(choices.clone()), None::<gtk::Expression>);
        let input = sender.input_sender().clone();
        let guard = updating.clone();
        picker.connect_selected_notify(move |picker| {
            if !guard.get() && picker.selected() != gtk::INVALID_LIST_POSITION {
                let _ = input.send(AppMsg::Settings(Message::SelectProfile(
                    picker.selected() as usize
                )));
            }
        });
        field("Connection profile", picker.upcast_ref(), 4);
        let local_path = field("Socket path", entry.upcast_ref(), 5);
        let remote = gtk::Grid::builder()
            .column_spacing(16)
            .row_spacing(10)
            .build();
        let fields = std::array::from_fn(|i| {
            let item = gtk::Entry::builder().hexpand(true).build();
            let title = label(["SSH host", "SSH port", "SSH user", "Remote socket"][i]);
            title.set_mnemonic_widget(Some(&item));
            let (col, row) = [(0, 0), (2, 0), (0, 1), (0, 2)][i];
            remote.attach(&title, col, row, 1, 1);
            remote.attach(&item, col + 1, row, if row == 0 { 1 } else { 3 }, 1);
            let input = sender.input_sender().clone();
            let guard = updating.clone();
            item.connect_changed(move |item| {
                if !guard.get() {
                    let _ = input.send(AppMsg::Settings(Message::RemoteField(
                        i,
                        item.text().to_string(),
                    )));
                }
            });
            item
        });
        fields[1].set_width_chars(5);
        fields[1].set_hexpand(false);
        let note = label(
            "Verify the host in ~/.ssh/known_hosts and load a key into your SSH agent. Test before switching. Bind paths and ports use the remote host. Loopback registry access is disabled.",
        );
        note.set_max_width_chars(65);
        note.add_css_class("workload-secondary");
        remote.attach(&note, 0, 3, 4, 1);
        grid.attach(&remote, 0, 6, 2, 1);
        field("Auto-connect on startup", auto.upcast_ref(), 7);
        let input = sender.input_sender().clone();
        let guard = updating.clone();
        entry.connect_changed(move |item| {
            if !guard.get() {
                let _ = input.send(AppMsg::Settings(Message::Path(item.text().to_string())));
            }
        });
        let input = sender.input_sender().clone();
        let guard = updating.clone();
        auto.connect_active_notify(move |item| {
            if !guard.get() {
                let _ = input.send(AppMsg::Settings(Message::Auto(item.is_active())));
            }
        });
        let test = button("Test connection", || Message::Start(Operation::Test));
        let reset = button("Reset to discovery", || Message::Reset);
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        buttons.append(&test);
        buttons.append(&reset);
        grid.attach(&buttons, 0, 8, 2, 1);
        let result = label("");
        result.set_max_width_chars(55);
        result.set_margin_start(24);
        tabs.append(&result);
        let recovery = label("");
        recovery.set_max_width_chars(70);
        recovery.set_selectable(true);
        recovery.add_css_class("result-banner");
        grid.attach(&recovery, 0, 9, 2, 1);
        let retry = button("Retry connection", || Message::Start(Operation::Connect));
        retry.add_css_class("suggested-action");
        buttons.append(&retry);
        let themes = appearance_page(&stack, sender, &updating);
        let page = gtk::Box::new(gtk::Orientation::Vertical, 16);
        stack.add_titled(&page, Some("terminal"), "Terminal");
        let heading = label("Container shell");
        heading.add_css_class("title-2");
        page.append(&heading);
        page.append(&label("Choose the executable for new interactive sessions. It must exist in the container. Docker uses the container’s configured user."));
        let shell = gtk::DropDown::from_strings(&[Shell::Sh.path(), Shell::Bash.path()]);
        shell.set_halign(gtk::Align::Start);
        shell.update_property(&[gtk::accessible::Property::Label("Container shell")]);
        let guard = updating.clone();
        let input = sender.input_sender().clone();
        shell.connect_selected_notify(move |choice| {
            if !guard.get() {
                let _ = input.send(AppMsg::Settings(Message::Shell(
                    if choice.selected() == 1 {
                        Shell::Bash
                    } else {
                        Shell::Sh
                    },
                )));
            }
        });
        page.append(&shell);
        page.append(&label("Only the current screen is retained. Closing the terminal clears it. Programs inside the container may keep their own history."));
        Self {
            actions,
            shell,
            themes,
            name,
            picker,
            choices,
            local_path,
            remote,
            fields,
            entry,
            auto,
            test,
            reset,
            save,
            cancel,
            result,
            updating,
            root,
            state,
            source,
            socket,
            engine,
            api,
            recovery,
            retry,
        }
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    fn update_profiles(&self, settings: &Settings) {
        let options: Vec<_> = std::iter::once("Local Engine".to_owned())
            .chain(
                settings
                    .saved
                    .profiles
                    .iter()
                    .map(|p| format!("SSH · {} · {}", p.identity(), p.socket)),
            )
            .chain(std::iter::once("New SSH profile…".to_owned()))
            .collect();
        if self.choices.n_items() as usize != options.len()
            || options.iter().enumerate().any(|(i, value)| {
                self.choices.string(u32::try_from(i).unwrap()).as_deref() != Some(value.as_str())
            })
        {
            self.choices.splice(
                0,
                self.choices.n_items(),
                &options.iter().map(String::as_str).collect::<Vec<_>>(),
            );
        }
        let profile = settings.draft.selected_profile();
        self.picker.set_selected(
            settings
                .draft
                .selected_ssh
                .map_or(0, |i| u32::try_from(i + 1).unwrap()),
        );
        self.picker.set_sensitive(!settings.switching());
        self.entry.set_visible(profile.is_none());
        self.local_path.set_visible(profile.is_none());
        self.reset.set_visible(profile.is_none());
        self.remote.set_visible(profile.is_some());
        self.remote.set_sensitive(!settings.switching());
        if let Some(p) = profile {
            for (field, text) in self
                .fields
                .iter()
                .zip([&p.host, &p.port, &p.user, &p.socket])
            {
                if field.text().as_str() != text {
                    field.set_text(text);
                }
            }
        }
        self.save.set_label(
            if !settings.preferences_only()
                && (settings.draft.selected_profile() != settings.saved.selected_profile())
            {
                "Save and switch"
            } else {
                "Save changes"
            },
        );
    }

    pub(super) fn update(&self, app: &App) {
        let view = &app.view;
        let settings = &app.settings;
        self.updating.set(true);
        self.name.set_label(&view.engine_name());
        self.update_profiles(settings);
        let path = settings
            .draft
            .socket
            .as_ref()
            .and_then(|p| p.to_str())
            .unwrap_or_default();
        if self.entry.text().as_str() != path {
            self.entry.set_text(path);
        }
        self.auto.set_active(settings.draft.auto_connect);
        self.shell
            .set_selected(u32::from(settings.draft.shell == Shell::Bash));
        self.shell.set_sensitive(!settings.switching());
        for (scheme, choice) in &self.themes {
            if *scheme == settings.draft.appearance {
                choice.set_active(true);
            }
            choice.set_sensitive(!settings.switching());
        }
        self.updating.set(false);
        let idle = settings.operation.is_none();
        let editable = !settings.switching();
        self.entry.set_sensitive(editable);
        self.auto.set_sensitive(editable);
        self.test.set_sensitive(idle);
        self.save
            .set_sensitive(idle && !app.settings_blocked() && settings.can_save());
        self.cancel.set_sensitive(editable);
        self.reset.set_sensitive(editable);
        self.retry.set_sensitive(
            idle && !app.settings_blocked()
                && settings.draft == settings.saved
                && !settings.needs_repair,
        );
        self.retry.set_label(if settings.paused {
            "Connect"
        } else {
            "Retry connection"
        });
        let result = if app.settings_blocked() {
            "Finish the current operation before switching connections."
        } else {
            &settings.result
        };
        self.result.set_label(result);
        self.result.set_visible(!result.is_empty());
        let (text, class) = match &view.connection {
            ConnectionState::Connecting => ("●  Connecting…".into(), "status-transitioning"),
            ConnectionState::Connected(_) => ("●  Connected".into(), "status-running"),
            ConnectionState::Disconnected(_) => ("●  Disconnected".into(), "status-unhealthy"),
            ConnectionState::Reconnecting { attempt, .. } => (
                format!("●  Reconnecting · attempt {attempt}"),
                "status-transitioning",
            ),
        };
        self.state.set_label(&text);
        self.state.set_css_classes(&[class]);
        self.source.set_label(source(view));
        self.socket.set_label(&socket(view));
        let (engine, api_version) = match &view.connection {
            ConnectionState::Connected(info) => {
                (info.engine_version.as_str(), info.api_version.as_str())
            }
            _ => ("Unavailable", "Unavailable"),
        };
        self.engine.set_label(engine);
        self.api.set_label(api_version);
        let message = recovery(view);
        self.recovery.set_visible(!message.is_empty());
        self.recovery.set_label(&message);
        self.retry
            .set_visible(settings.paused || (!message.is_empty() && view.endpoint.is_some()));
    }
}
