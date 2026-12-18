use super::{
    App, AppMsg, AppWidgets, Destination, Detail, ReadGeneration,
    resource_view::{append_field, clear, map_text, wrapped},
    style::icon,
};
use crate::domain::{
    ContainerId, ContainerState, ContainerSummary, ContainerWorkload, NetworkId, NetworkLink,
    NetworkSummary, ResourceCategoryKind,
};
use relm4::{
    ComponentSender,
    gtk::{self, pango, prelude::*},
};

pub(super) fn create_button(
    window: &relm4::adw::ApplicationWindow,
    store: crate::sync::InventoryStore,
    sender: &ComponentSender<App>,
) -> gtk::Button {
    use relm4::adw::{self, prelude::*};
    let button = gtk::Button::new();
    button.set_child(Some(
        &adw::ButtonContent::builder()
            .icon_name("list-add-symbolic")
            .label("Create network")
            .build(),
    ));
    button.update_property(&[gtk::accessible::Property::Label("Create network")]);
    button.add_css_class("suggested-action");
    button.set_hexpand(true);
    button.set_halign(gtk::Align::End);
    let window = window.downgrade();
    let input = sender.input_sender().clone();
    button.connect_clicked(move |_| {
        let Some(window) = window.upgrade() else {
            return;
        };
        let snapshot = store.current().snapshot;
        let generation = snapshot.generation;
        let dialog = adw::MessageDialog::new(
            Some(&window),
            Some("Create network"),
            Some(concat!(
                "Create a local bridge outside Compose. ",
                "Leave all address fields blank for automatic IPv4 settings."
            )),
        );
        dialog.add_responses(&[("cancel", "Cancel"), ("create", "Create network")]);
        dialog.set_close_response("cancel");
        dialog.set_default_response(Some("create"));
        dialog.set_response_appearance("create", adw::ResponseAppearance::Suggested);
        dialog.set_response_enabled("create", false);
        let form = gtk::Grid::builder()
            .column_spacing(12)
            .row_spacing(10)
            .build();
        let entries = [
            network_field(&form, 0, "Network name", "storefront"),
            network_field(&form, 1, "Subnet", "10.42.0.0/24"),
            network_field(&form, 2, "IP range", "10.42.0.128/25"),
            network_field(&form, 3, "Gateway", "10.42.0.1"),
        ];
        let internal = gtk::CheckButton::with_label("Internal network (restrict external access)");
        form.attach(&internal, 0, 4, 2, 1);
        let hint = wrapped("Enter an unused network name.");
        hint.set_selectable(false);
        form.attach(&hint, 0, 5, 2, 1);
        let weak = dialog.downgrade();
        let refs = entries.each_ref().map(gtk::Entry::downgrade);
        let validate = std::rc::Rc::new(move || {
            let text = |i: usize| refs[i].upgrade().map(|e| e.text()).unwrap_or_default();
            let request = crate::domain::NewNetwork::parse(
                &text(0),
                &text(1),
                &text(2),
                &text(3),
                internal.is_active(),
            )?;
            request.check(&snapshot.networks.values)?;
            Ok::<_, crate::domain::GatewayError>(request)
        });
        for entry in &entries {
            let validate = validate.clone();
            let weak = weak.clone();
            let hint = hint.clone();
            entry.connect_changed(move |_| {
                let Some(dialog) = weak.upgrade() else { return };
                let result = validate();
                dialog.set_response_enabled("create", result.is_ok());
                if let Err(error) = result {
                    hint.set_label(&error.safe_message);
                    hint.add_css_class("error");
                } else {
                    hint.set_label("Docker will check for conflicts before creation.");
                    hint.remove_css_class("error");
                }
            });
        }
        dialog.set_extra_child(Some(&form));
        entries[0].grab_focus();
        let input = input.clone();
        dialog.connect_response(None, move |_, response| {
            if response == "create" {
                if let Ok(request) = validate() {
                    let _ = input.send(AppMsg::CreateNetwork(generation, request));
                }
            }
        });
        dialog.present();
    });
    button
}

fn network_field(form: &gtk::Grid, row: i32, title: &str, example: &str) -> gtk::Entry {
    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.);
    let entry = gtk::Entry::new();
    entry.set_hexpand(true);
    entry.set_activates_default(true);
    entry.set_placeholder_text(Some(example));
    entry.update_property(&[gtk::accessible::Property::Label(title)]);
    form.attach(&label, 0, row, 1, 1);
    form.attach(&entry, 1, row, 1, 1);
    entry
}

fn matches(network: &NetworkSummary, query: &str) -> bool {
    let contains = |field: &str| field.to_lowercase().contains(query);
    query.is_empty()
        || contains(&network.name)
        || contains(network.id.as_str())
        || network.driver.as_deref().is_some_and(contains)
        || network.scope.as_deref().is_some_and(contains)
        || network
            .labels
            .iter()
            .any(|(key, value)| contains(key) || contains(value))
}

pub(super) fn selected_network<'a>(
    networks: &'a [NetworkSummary],
    id: &NetworkId,
    query: &str,
) -> Option<&'a NetworkSummary> {
    networks
        .iter()
        .find(|network| network.id == *id && matches(network, &query.trim().to_lowercase()))
}

pub(super) fn update(
    app: &App,
    widgets: &mut AppWidgets,
    entering: bool,
    sender: &ComponentSender<App>,
) {
    let ready = app.can_create_network();
    widgets.create_network.set_sensitive(ready);
    widgets.create_network.set_tooltip_text(if ready {
        None
    } else if app.network_creating {
        Some("Creating a network…")
    } else {
        Some("Connect and refresh networks first.")
    });
    let networks = &app.view.snapshot.networks;
    let query = app.networks.query.trim().to_lowercase();
    let mut visible: Vec<_> = networks
        .values
        .iter()
        .filter(|network| matches(network, &query))
        .collect();
    visible.sort_by_cached_key(|network| (network.name.to_lowercase(), &network.id));
    let filtered = !query.is_empty();
    let empty = super::feedback::empty_message(
        networks.freshness,
        filtered && !networks.values.is_empty(),
        "networks",
    );
    widgets.set_count(
        networks.freshness,
        visible.len(),
        networks.values.len(),
        filtered,
    );

    let detail = match &app.destination {
        Destination::Network(detail) => Some(detail),
        _ => None,
    };
    let active = detail.and_then(|d| {
        d.value
            .as_ref()
            .or_else(|| selected_network(&networks.values, &d.key, ""))
    });
    if let Some(network) = active {
        widgets.resource.set_label(&network.name);
    }
    widgets
        .network_details
        .update(active.zip(detail), visible.is_empty(), app, sender);
    widgets.networks_list.update(
        visible
            .into_iter()
            .map(|network| (network.id.clone(), network.name.clone())),
        |id, name| network_row(id, name, sender),
        app.networks.selected.as_ref(),
        active.map(|network| &network.id),
        &empty,
        entering,
    );
}

fn network_row(id: &NetworkId, name: &str, sender: &ComponentSender<App>) -> gtk::Button {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&gtk::Image::from_icon_name(icon(
        "wr-network-symbolic",
        "network-wired-symbolic",
    )));
    let label = gtk::Label::new(Some(name));
    label.set_xalign(0.);
    label.set_hexpand(true);
    label.set_ellipsize(pango::EllipsizeMode::Middle);
    label.add_css_class("resource-name");
    row.append(&label);
    let short = gtk::Label::new(Some(id.display_short()));
    short.add_css_class("workload-secondary");
    row.append(&short);
    let button = gtk::Button::new();
    button.add_css_class("flat");
    button.set_hexpand(true);
    button.set_child(Some(&row));
    let hint = format!("Inspect network {name} · {id}");
    button.set_tooltip_text(Some(&hint));
    button.update_property(&[gtk::accessible::Property::Label(&hint)]);
    let input = sender.input_sender().clone();
    let key = id.clone();
    button.connect_clicked(move |_| {
        let _ = input.send(AppMsg::SelectNetwork(key.clone()));
    });
    button
}

pub(super) struct NetworkDetailsView {
    root: gtk::Box,
    selected: Option<NetworkId>,
    details: gtk::Box,
    inspect: gtk::Box,
    rendered: Option<RenderKey>,
}

#[derive(PartialEq)]
struct RenderKey {
    generation: ReadGeneration,
    loaded: bool,
    linking: bool,
    current: bool,
    containers: Option<std::time::SystemTime>,
}

type NetworkDetail = Detail<NetworkId, NetworkSummary>;

fn owner<'a>(containers: &'a [ContainerSummary], key: &str) -> Option<&'a ContainerSummary> {
    let mut matches = containers.iter().filter(|item| item.id.as_str() == key);
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

pub(super) fn can_open(app: &App, generation: ReadGeneration, id: &ContainerId) -> bool {
    let Destination::Network(detail) = &app.destination else {
        return false;
    };
    detail.generation == generation
        && app.can_mutate(ResourceCategoryKind::Networks)
        && detail
            .value
            .as_ref()
            .and_then(|n| n.endpoints.as_ref())
            .is_some_and(|items| items.contains_key(id.as_str()))
        && owner(&app.view.snapshot.containers.values, id.as_str()).is_some()
}

fn flag(value: Option<bool>) -> Option<&'static str> {
    value.map(|enabled| if enabled { "Yes" } else { "No" })
}

impl NetworkDetailsView {
    pub(super) fn new() -> Self {
        Self {
            root: gtk::Box::new(gtk::Orientation::Vertical, 16),
            selected: None,
            details: gtk::Box::new(gtk::Orientation::Vertical, 14),
            inspect: gtk::Box::new(gtk::Orientation::Vertical, 12),
            rendered: None,
        }
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    fn update(
        &mut self,
        selected: Option<(&NetworkSummary, &NetworkDetail)>,
        empty: bool,
        app: &App,
        sender: &ComponentSender<App>,
    ) {
        let Some((network, detail)) = selected else {
            self.selected = None;
            self.rendered = None;
            clear(&self.root);
            let prompt = gtk::Label::new(Some(if empty {
                "No network selected."
            } else {
                "Select a network to see its details."
            }));
            prompt.add_css_class("dim-label");
            prompt.set_vexpand(true);
            prompt.set_wrap(true);
            self.root.append(&prompt);
            return;
        };
        let current = app.can_mutate(ResourceCategoryKind::Networks);
        let key = RenderKey {
            generation: detail.generation,
            loaded: detail.value.is_some() || detail.error.is_some(),
            linking: app.network_linking,
            current,
            containers: app.view.snapshot.containers.refreshed_at,
        };
        if self.rendered.as_ref() == Some(&key) {
            return;
        }
        self.rendered = Some(key);
        if self.selected.as_ref() != Some(&network.id) {
            clear(&self.root);
            self.selected = Some(network.id.clone());
            self.details = gtk::Box::new(gtk::Orientation::Vertical, 14);
            self.inspect = gtk::Box::new(gtk::Orientation::Vertical, 12);
            let title = gtk::Label::new(Some(&network.name));
            title.set_xalign(0.);
            title.set_selectable(true);
            title.add_css_class("containers-page-title");
            title.set_ellipsize(pango::EllipsizeMode::Middle);
            title.set_tooltip_text(Some(&network.name));
            title.set_max_width_chars(24);
            self.root.append(&title);
            super::resource_view::append_tabs(&self.root, &self.details, &self.inspect);
        }
        clear(&self.details);
        clear(&self.inspect);
        let fields = gtk::Grid::new();
        append_field(&fields, 0, "Driver", network.driver.as_deref());
        let mut row = 1;
        for range in &network.ranges {
            append_field(&fields, row, "Subnet", range.subnet.as_deref());
            append_field(&fields, row + 1, "Gateway", range.gateway.as_deref());
            row += 2;
            if let Some(range) = &range.ip_range {
                append_field(&fields, row, "IP range", Some(range));
                row += 1;
            }
        }
        if network.ranges.is_empty() {
            append_field(&fields, row, "Addressing", None);
        }
        self.details.append(&fields);
        let metadata = gtk::Grid::new();
        append_field(&metadata, 0, "Network ID", Some(network.id.as_str()));
        append_field(&metadata, 1, "Scope", network.scope.as_deref());
        append_field(&metadata, 2, "Internal", flag(network.internal));
        append_field(&metadata, 3, "Attachable", flag(network.attachable));
        append_field(&metadata, 4, "Ingress", flag(network.ingress));
        append_field(&metadata, 5, "Labels", Some(&map_text(&network.labels)));
        self.inspect.append(&metadata);
        if detail.value.is_none() {
            self.details.append(&wrapped(
                detail.error.as_deref().unwrap_or("Inspecting network…"),
            ));
            return;
        }
        self.append_links(network, detail, current, app, sender);
    }

    fn append_links(
        &self,
        network: &NetworkSummary,
        detail: &NetworkDetail,
        current: bool,
        app: &App,
        sender: &ComponentSender<App>,
    ) {
        let title = wrapped("Connected containers");
        title.add_css_class("title-3");
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        title.set_hexpand(true);
        header.append(&title);
        let containers = &app.view.snapshot.containers.values;
        let editable = current && !app.network_linking;
        if NetworkLink::eligible(network) {
            let mut candidates: Vec<_> = containers
                .iter()
                .filter_map(|c| NetworkLink::review(network, c))
                .filter(|link| !link.disconnecting())
                .collect();
            candidates.sort_by_cached_key(|link| link.container_name.to_lowercase());
            let button = gtk::Button::new();
            button.set_child(Some(
                &relm4::adw::ButtonContent::builder()
                    .icon_name("list-add-symbolic")
                    .label("Connect")
                    .build(),
            ));
            button.update_property(&[gtk::accessible::Property::Label("Connect container")]);
            button.set_sensitive(editable && !candidates.is_empty());
            if candidates.is_empty() {
                button.set_tooltip_text(Some("No eligible running containers to connect."));
            }
            review_on_click(&button, detail.generation, candidates, sender);
            header.append(&button);
        }
        self.details.append(&header);
        if app.network_linking {
            self.details.append(&wrapped("Updating attachment…"));
        }
        if !current {
            self.details.append(&wrapped(
                "Waiting for current inventory to verify containers.",
            ));
        }
        append_members(
            &self.details,
            network,
            current.then_some(containers.as_slice()),
            editable,
            detail.generation,
            sender,
        );
    }
}

pub(super) fn can_change(app: &App, generation: ReadGeneration, link: &NetworkLink) -> bool {
    let Destination::Network(detail) = &app.destination else {
        return false;
    };
    detail.generation == generation
        && !app.network_linking
        && app.can_mutate(ResourceCategoryKind::Networks)
        && !app.in_flight.contains(&link.container)
        && detail.value.as_ref().is_some_and(|network| {
            link.check(network, &app.view.snapshot.containers.values, false)
                .is_ok()
        })
}

fn review_on_click(
    button: &gtk::Button,
    generation: ReadGeneration,
    candidates: Vec<NetworkLink>,
    sender: &ComponentSender<App>,
) {
    use relm4::adw::{self, prelude::*};
    let input = sender.input_sender().clone();
    let candidates = std::rc::Rc::new(candidates);
    button.connect_clicked(move |button| {
        let Some(window) = button.root().and_then(|r| r.downcast::<gtk::Window>().ok()) else { return; };
        if let Some(popover) = button.ancestor(gtk::Popover::static_type()).and_then(|p| p.downcast::<gtk::Popover>().ok()) {
            popover.popdown();
        }
        let Some(first) = candidates.first() else { return; };
        let (action, warning, style) = if first.disconnecting() {
            (
                "Disconnect",
                concat!(
                    "Disconnecting can interrupt active connections and make services unreachable. ",
                    "Reconnecting may assign a different IP address."
                ),
                adw::ResponseAppearance::Destructive,
            )
        } else {
            (
                "Connect",
                "This running container will gain access to the network. Other peers may reach its services.",
                adw::ResponseAppearance::Suggested,
            )
        };
        let dialog = adw::MessageDialog::new(Some(&window), Some(&format!("{action} container?")), Some(warning));
        dialog.add_responses(&[("cancel", "Cancel"), ("apply", action)]);
        dialog.set_close_response("cancel");
        dialog.set_default_response(Some("cancel"));
        dialog.set_response_appearance("apply", style);
        let form = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let names = candidates.iter().map(|l| format!("{} · {}", l.container_name.chars().take(24).collect::<String>(), l.container.display_short())).collect::<Vec<_>>();
        let choice = gtk::DropDown::from_strings(&names.iter().map(String::as_str).collect::<Vec<_>>());
        choice.update_property(&[gtk::accessible::Property::Label("Running container")]);
        choice.set_enable_search(true);
        choice.set_visible(!first.disconnecting());
        form.append(&choice);
        let summary = super::image_view::wrapped("");
        summary.set_max_width_chars(40);
        let links = candidates.clone();
        let show = move |choice: &gtk::DropDown, label: &gtk::Label| {
            if let Some(link) = links.get(choice.selected() as usize) {
                label.set_label(&format!("Network  {}\n{}\n\nContainer  {}\n{}", link.network_name, link.network, link.container_name, link.container));
            }
        };
        show(&choice, &summary);
        form.append(&summary);
        choice.connect_selected_notify(move |choice| show(choice, &summary));
        dialog.set_extra_child(Some(&form));
        let input = input.clone();
        let links = candidates.clone();
        dialog.connect_response(None, move |_, response| {
            if response == "apply" {
                if let Some(link) = links.get(choice.selected() as usize) {
                    let _ = input.send(AppMsg::ChangeNetworkLink(generation, link.clone()));
                }
            }
        });
        dialog.present();
    });
}

fn append_members(
    parent: &gtk::Box,
    network: &NetworkSummary,
    containers: Option<&[ContainerSummary]>,
    editable: bool,
    generation: ReadGeneration,
    sender: &ComponentSender<App>,
) {
    let Some(items) = network.endpoints.as_ref() else {
        parent.append(&wrapped("Attachment information unavailable."));
        return;
    };
    if items.is_empty() {
        parent.append(&wrapped("No containers attached."));
        return;
    }
    let grid = gtk::Grid::new();
    grid.add_css_class("workload-table");
    grid.add_css_class("volume-attachments");
    grid.set_overflow(gtk::Overflow::Hidden);
    grid.set_hexpand(true);
    for (column, heading) in (0..).zip(["Container", "IP address", ""]) {
        let label = gtk::Label::new(Some(heading));
        label.add_css_class("workload-header");
        label.add_css_class("heading");
        label.set_xalign(0.);
        grid.attach(&label, column, 0, 1, 1);
    }
    for (row, (key, endpoint)) in (1..).step_by(2).zip(items) {
        let identity = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        identity.set_hexpand(true);
        identity.set_tooltip_text(Some(key));
        if let Some(container) = containers.and_then(|values| owner(values, key)) {
            let member = ContainerWorkload::new(container, false);
            let dot = gtk::Label::new(Some("●"));
            dot.add_css_class(if container.state == ContainerState::Running {
                "status-running"
            } else {
                "status-stopped"
            });
            let state = super::workload_view::state_text(&container.state);
            identity.append(&dot);
            let member_info = gtk::Box::new(gtk::Orientation::Vertical, 2);
            let label = gtk::Label::new(Some(member.display_name()));
            label.add_css_class("workload-primary");
            label.set_ellipsize(pango::EllipsizeMode::Middle);
            let link = gtk::Button::new();
            link.add_css_class("flat");
            link.add_css_class("workload-name-button");
            link.set_child(Some(&label));
            link.set_tooltip_text(Some(&format!("Open {} · {key}", member.display_name())));
            let input = sender.input_sender().clone();
            let id = container.id.clone();
            link.connect_clicked(move |_| {
                let _ = input.send(AppMsg::OpenNetworkMember(generation, id.clone()));
            });
            member_info.append(&link);
            let status = gtk::Label::new(Some(state));
            status.set_xalign(0.);
            status.add_css_class("workload-secondary");
            member_info.append(&status);
            identity.append(&member_info);
            if let Some(link) =
                NetworkLink::review(network, container).filter(NetworkLink::disconnecting)
            {
                let menu = gtk::MenuButton::new();
                menu.set_icon_name(icon("wr-more-symbolic", "view-more-symbolic"));
                menu.set_valign(gtk::Align::Center);
                menu.set_margin_end(8);
                menu.set_sensitive(editable);
                let name = format!("Attachment actions for {}", member.display_name());
                menu.update_property(&[gtk::accessible::Property::Label(&name)]);
                menu.set_tooltip_text(Some(&name));
                let popover = gtk::Popover::new();
                popover.set_halign(gtk::Align::End);
                let button = gtk::Button::with_label("Disconnect…");
                button.add_css_class("flat");
                review_on_click(&button, generation, vec![link], sender);
                popover.set_child(Some(&button));
                menu.set_popover(Some(&popover));
                grid.attach(&menu, 2, row, 1, 1);
            }
        } else {
            identity.append(&wrapped(&format!(
                "{} · Unverified",
                endpoint.name.as_deref().unwrap_or(key)
            )));
        }
        grid.attach(&identity, 0, row, 1, 1);
        let address = match (&endpoint.ipv4, &endpoint.ipv6) {
            (Some(v4), Some(v6)) => format!("{v4}\n{v6}"),
            (Some(ip), None) | (None, Some(ip)) => ip.clone(),
            (None, None) => "Unavailable".to_owned(),
        };
        let address = wrapped(&address);
        address.set_hexpand(true);
        grid.attach(&address, 1, row, 1, 1);
        if row > 1 {
            grid.attach(
                &gtk::Separator::new(gtk::Orientation::Horizontal),
                0,
                row - 1,
                3,
                1,
            );
        }
    }
    parent.append(&grid);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn network(name: &str, id: &str) -> NetworkSummary {
        NetworkSummary {
            id: NetworkId::new(id).unwrap(),
            name: name.into(),
            driver: None,
            scope: None,
            internal: None,
            attachable: None,
            ingress: None,
            labels: std::collections::BTreeMap::new(),
            ranges: vec![],
            endpoints: None,
        }
    }

    #[test]
    fn network_switches_reject_late_results_and_wrong_identity() {
        let old = ReadGeneration {
            connection: crate::domain::ConnectionGeneration(1),
            selection: 2,
        };
        let latest = ReadGeneration {
            selection: 3,
            ..old
        };
        let a = network("same", "abc");
        let b = network("same", "def");
        let mut detail = NetworkDetail::new(b.id.clone(), latest);
        detail.complete(old, Ok(a.clone()), |n| &n.id);
        detail.complete(old, Ok(b.clone()), |n| &n.id);
        assert!(detail.value.is_none() && detail.error.is_none());
        detail.complete(latest, Ok(a.clone()), |n| &n.id);
        assert!(detail.value.is_none() && detail.error.is_some());
        let mut detail = NetworkDetail::new(b.id.clone(), latest);
        detail.complete(latest, Ok(b.clone()), |n| &n.id);
        detail.complete(old, Ok(a), |n| &n.id);
        assert_eq!(detail.value, Some(b));
    }

    fn running_container() -> ContainerSummary {
        ContainerSummary {
            id: ContainerId::new("abc123456789xyz").unwrap(),
            names: vec!["/web".into()],
            state: ContainerState::Running,
            image_reference: None,
            image_id: None,
            created_at: None,
            status: None,
            health: None,
            ports: vec![],
            mounts: vec![],
            networks: vec![],
            labels: std::collections::BTreeMap::new(),
        }
    }

    #[test]
    fn network_links_require_full_ids_current_membership_and_running_peers() {
        let mut net = network("build", &"ab".repeat(32));
        net.driver = Some("bridge".into());
        net.scope = Some("local".into());
        net.ingress = Some(false);
        net.endpoints = Some(std::collections::BTreeMap::new());
        let mut item = running_container();
        assert!(NetworkLink::review(&net, &item).is_none());
        item.id = ContainerId::new("cd".repeat(32)).unwrap();
        let connect = NetworkLink::review(&net, &item).unwrap();
        assert!(!connect.disconnecting());
        let mut replacement = net.clone();
        replacement.id = NetworkId::new("ef".repeat(32)).unwrap();
        assert!(connect.check(&replacement, &[item.clone()], false).is_err());
        for name in ["bridge", "host", "none"] {
            replacement.name = name.to_owned();
            assert!(!NetworkLink::eligible(&replacement));
        }
        item.state = ContainerState::Paused;
        assert!(NetworkLink::review(&net, &item).is_none());
        item.state = ContainerState::Running;
        item.networks.push(crate::domain::NetworkAttachment {
            name: net.name.clone(),
            id: Some(net.id.clone()),
        });
        assert!(NetworkLink::review(&net, &item).is_none());
        net.endpoints.as_mut().unwrap().insert(
            item.id.to_string(),
            crate::domain::NetworkEndpoint::default(),
        );
        assert!(NetworkLink::review(&net, &item).is_none());
    }

    #[test]
    fn network_owners_require_one_exact_container_id() {
        let item = running_container();
        let items = [item.clone(), item];
        for key in ["web", "/web", "abc123456789", "lb-network", ""] {
            assert!(owner(&items[..1], key).is_none());
        }
        let key = items[0].id.as_str();
        assert_eq!(owner(&items[..1], key), Some(&items[0]));
        assert!(owner(&items, key).is_none());
    }

    #[test]
    fn duplicate_names_and_prefixes_never_substitute_for_removed_or_filtered_ids() {
        let first = network("build", "abcdef012345a");
        let mut second = network("build", "abcdef012345b");
        second.labels.insert(
            crate::domain::COMPOSE_PROJECT_LABEL.into(),
            "Storefront".into(),
        );
        let inventory = [first, second];
        let id = &inventory[1].id;
        assert_eq!(
            selected_network(&inventory, id, " StoreFront "),
            Some(&inventory[1])
        );
        assert_eq!(
            selected_network(&inventory, id, "345B"),
            Some(&inventory[1])
        );
        assert!(selected_network(&inventory, &inventory[0].id, "storefront").is_none());
        assert!(selected_network(&inventory[..1], id, "build").is_none());
    }

    #[test]
    fn builtins_are_searchable_only_when_observed_and_flags_preserve_unknowns() {
        for name in ["bridge", "host", "none"] {
            let item = network(name, name);
            assert!(selected_network(&[], &item.id, name).is_none());
            assert!(matches(&item, name));
            assert_eq!(flag(item.internal), None);
        }
        assert_eq!(flag(Some(false)), Some("No"));
        assert_eq!(flag(Some(true)), Some("Yes"));
    }
}
