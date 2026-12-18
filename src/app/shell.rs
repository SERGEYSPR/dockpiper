use super::style::icon;
use super::{
    App, AppMsg, MainPage,
    image_view::{ImageDetailsView, ImagesView},
    inspection_view::InspectionView,
    network_view::NetworkDetailsView,
    overview_view::OverviewView,
    project_view::ProjectView,
    settings_view::SettingsView,
    volume_view::VolumeDetailsView,
    workload_view::{WorkloadSelection, WorkloadView},
};
use crate::domain::{
    ComposeProjectName, ConnectionState, ContainerId, ImageId, NetworkId, VolumeName, WorkloadMode,
    WorkloadStatus,
};
use relm4::adw::prelude::*;
use relm4::{ComponentSender, adw, gtk, prelude::*};

pub(super) struct AppWidgets {
    endpoint: Option<crate::domain::EngineEndpoint>,
    pub(super) window: adw::ApplicationWindow,
    pub(super) engine: EngineSummary,
    pub(super) settings: SettingsView,
    settings_nav: gtk::Button,
    overview_nav: gtk::Button,
    pub(super) overview: OverviewView,
    pub(super) breadcrumb: gtk::Label,
    pub(super) feedback: super::feedback::FeedbackView,
    detail_refresh: gtk::Button,
    pub(super) containers_nav: gtk::Button,
    pub(super) images_nav: gtk::Button,
    builds_nav: gtk::Button,
    pub(super) builds_list: SplitView<crate::domain::builds::Attempt, super::build_view::Row>,
    pub(super) build_details: super::build_view::Details,
    pub(super) networks_nav: gtk::Button,
    pub(super) volumes_nav: gtk::Button,
    pub(super) page_controls: gtk::Box,
    pub(super) heading: gtk::Label,
    count: gtk::Label,
    workload_filters: gtk::Box,
    image_usage: gtk::DropDown,
    pub(super) containers_list: ListWidgets<WorkloadSelection>,
    pub(super) images_list: ListWidgets<ImageId>,
    pub(super) networks_list: SplitView<NetworkId, String>,
    pub(super) network_details: NetworkDetailsView,
    pub(super) volumes_list: SplitView<VolumeName, String>,
    toolbar: gtk::Box,
    pub(super) parent_link: gtk::Button,
    pub(super) resource: gtk::Label,
    resource_slash: gtk::Label,
    pub(super) stack: gtk::Stack,
    pub(super) workloads: WorkloadView,
    pub(super) batch: super::bulk::Bar,
    pub(super) metrics: super::workload_view::RowMonitor,
    pub(super) project: ProjectView,
    pub(super) inspection: InspectionView,
    pub(super) run: Option<super::run_view::RunView>,
    run_button: gtk::Button,
    pub(super) create_network: gtk::Button,
    pub(super) create_volume: gtk::Button,
    pub(super) registry: super::registry_view::RegistryView,
    pub(super) images: ImagesView,
    pub(super) image_details: ImageDetailsView,
    pub(super) volume_details: VolumeDetailsView,
    pub(super) presented_removal: Option<ContainerId>,
    pub(super) presented_project_deletion: Option<ComposeProjectName>,
    pub(super) presented_image_removal: Option<(ImageId, String)>,
    pub(super) presented_volume_removal: Option<VolumeName>,
}

// Every page keeps its own GTK entry and scrolled window in the stack.
// A delayed search notification always belongs to the page that emitted it.
pub(super) struct ListWidgets<K> {
    search: gtk::SearchEntry,
    rows: Vec<(K, gtk::Button)>,
    origin_index: Option<usize>,
    scroll: gtk::ScrolledWindow,
    offset: (f64, f64),
}

impl<K: Eq> ListWidgets<K> {
    fn new(
        page: MainPage,
        placeholder: &str,
        controls: &gtk::Box,
        sender: &ComponentSender<App>,
    ) -> Self {
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some(placeholder));
        search.update_property(&[gtk::accessible::Property::Label(placeholder)]);
        search.set_hexpand(true);
        search.set_max_width_chars(49);
        search.add_css_class("page-search");
        search.set_halign(gtk::Align::Start);
        controls.append(&search);
        let input = sender.input_sender().clone();
        search.connect_changed(move |entry| {
            let _ = input.send(AppMsg::SearchChanged(page, entry.text().to_string()));
        });
        Self {
            search,
            rows: Vec::new(),
            origin_index: None,
            scroll: gtk::ScrolledWindow::builder()
                .hexpand(true)
                .vexpand(true)
                .build(),
            offset: (0.0, 0.0),
        }
    }

    fn save_position(&mut self) {
        if self.scroll.is_mapped() {
            self.offset = (
                self.scroll.hadjustment().value(),
                self.scroll.vadjustment().value(),
            );
        }
    }

    pub(super) fn focused(&self) -> Option<usize> {
        self.rows.iter().position(|(_, button)| button.has_focus())
    }

    pub(super) fn remember(&mut self, key: &K) {
        self.origin_index = self.rows.iter().position(|(id, _)| id == key);
    }

    pub(super) fn restore(
        &mut self,
        rows: Vec<(K, gtk::Button)>,
        selected: Option<&K>,
        focused: Option<usize>,
        entering: bool,
    ) {
        let origin = self.origin_index.take();
        let target = if entering {
            selected
                .and_then(|id| rows.iter().position(|(key, _)| key == id))
                .or(origin)
        } else {
            focused.map(|index| {
                rows.iter()
                    .position(|(key, _)| key == &self.rows[index].0)
                    .unwrap_or(index)
            })
        };
        for (key, button) in &rows {
            if let Some(row) = button.parent() {
                if Some(key) == selected {
                    row.add_css_class("selected-row");
                } else {
                    row.remove_css_class("selected-row");
                }
            }
        }
        self.rows = rows;
        let viewport = self.scroll.child().and_downcast::<gtk::Viewport>();
        if entering {
            if let Some(viewport) = &viewport {
                viewport.set_scroll_to_focus(false);
            }
        }
        if let Some(index) = target {
            if let Some((_, button)) = self.rows.get(index).or_else(|| self.rows.last()) {
                button.grab_focus();
            } else {
                self.search.grab_focus();
            }
        }
        if entering {
            self.scroll.hadjustment().set_value(self.offset.0);
            self.scroll.vadjustment().set_value(self.offset.1);
            if let Some(viewport) = viewport {
                viewport.set_scroll_to_focus(true);
            }
        }
    }
}

/// A searchable, independently scrolling list and detail pane. The resource
/// view supplies row content and stable keys, including for duplicate titles.
pub(super) struct SplitView<K, V> {
    cached: std::collections::BTreeMap<K, (V, gtk::Box, gtk::Button)>,
    panes: std::rc::Rc<SplitPanes>,
    list: ListWidgets<K>,
    rows: gtk::Box,
    empty: gtk::Label,
    detail_scroll: gtk::ScrolledWindow,
    active: Option<K>,
}

struct SplitPanes {
    root: gtk::Box,
    left: gtk::Box,
    right: gtk::Box,
    back: gtk::Button,
    selected: std::cell::Cell<bool>,
}

impl SplitPanes {
    fn show(&self, selected: bool) {
        self.selected.set(selected);
        let collapsed = self.back.get_visible();
        self.left.set_visible(!collapsed || !selected);
        self.right.set_visible(!collapsed || selected);
    }

    fn resize(&self, width: i32) {
        if width >= 1480 {
            self.root.add_css_class("spacious");
        } else {
            self.root.remove_css_class("spacious");
        }
        let collapsed = width < 1100;
        self.left.set_width_request(if collapsed {
            -1
        } else {
            (width - rail_width(width) - 64) / 3
        });
        self.left.set_hexpand(collapsed);
        self.back.set_visible(collapsed);
        self.show(self.selected.get());
    }
}

impl<K: Ord + Clone, V: Eq> SplitView<K, V> {
    pub(super) fn set_search(&self, query: &str) {
        if self.list.search.text() != query {
            self.list.search.set_text(query);
        }
    }

    pub(super) fn clear_search(&self) {
        self.list.search.set_text("");
    }

    pub(super) fn new(
        window: &adw::ApplicationWindow,
        page: MainPage,
        placeholder: &str,
        detail: &gtk::Box,
        sender: &ComponentSender<App>,
    ) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        root.add_css_class("resource-split");
        let left = gtk::Box::new(gtk::Orientation::Vertical, 0);
        left.add_css_class("workload-table");
        let list = ListWidgets::new(page, placeholder, &left, sender);
        list.search.set_halign(gtk::Align::Fill);
        list.search.set_max_width_chars(16);
        list.search.set_margin_all(14);
        list.scroll.set_hexpand(false);
        list.scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let empty = gtk::Label::new(None);
        empty.set_wrap(true);
        empty.set_margin_all(16);
        empty.add_css_class("dim-label");
        rows.append(&empty);
        list.scroll.set_child(Some(&rows));
        left.append(&list.scroll);
        root.append(&left);

        let right = gtk::Box::new(gtk::Orientation::Vertical, 8);
        right.add_css_class("workload-table");
        let back = gtk::Button::with_label(&format!("Back to {}", page.title().to_lowercase()));
        back.add_css_class("flat");
        back.set_halign(gtk::Align::Start);
        let input = sender.input_sender().clone();
        back.connect_clicked(move |_| {
            let _ = input.send(match page {
                MainPage::Networks => AppMsg::ShowNetworks,
                MainPage::Builds => AppMsg::ShowBuilds,
                MainPage::Volumes => AppMsg::ShowVolumes,
                _ => AppMsg::Back,
            });
        });
        right.append(&back);
        detail.set_margin_all(18);
        let detail_scroll = page_scroll(detail);
        right.append(&detail_scroll);
        root.append(&right);

        // Use the same toplevel measurement as the navigation rail. The
        // selected child can never force a change to the collapse threshold.
        let panes = std::rc::Rc::new(SplitPanes {
            root,
            left,
            right,
            back,
            selected: std::cell::Cell::new(false),
        });
        let layout = panes.clone();
        window.connect_realize(move |window| {
            if let Some(surface) = window.surface() {
                let layout = layout.clone();
                surface.connect_layout(move |_, width, _| layout.resize(width));
            }
        });
        Self {
            cached: std::collections::BTreeMap::new(),
            panes,
            list,
            rows,
            empty,
            detail_scroll,
            active: None,
        }
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.panes.root
    }

    pub(super) fn update(
        &mut self,
        items: impl Iterator<Item = (K, V)>,
        render: impl Fn(&K, &V) -> gtk::Button,
        selected: Option<&K>,
        active: Option<&K>,
        empty_message: &str,
        entering: bool,
    ) {
        let focus = self.list.focused();
        let returning = self.active.is_some() && active.is_none();
        if let Some(key) = &self.active {
            self.list.remember(key);
        }
        let changed = self.active.as_ref() != active;
        if changed {
            self.detail_scroll.vadjustment().set_value(0.);
            self.detail_scroll.hadjustment().set_value(0.);
            self.active = active.cloned();
        }
        self.panes.show(active.is_some());
        self.empty.set_label(empty_message);
        let mut previous = std::mem::take(&mut self.cached);
        let mut after = self.empty.clone().upcast::<gtk::Widget>();
        let mut rows = Vec::new();
        for (key, value) in items {
            let (row, button) = if let Some((old, row, button)) = previous.remove(&key) {
                if old == value {
                    (row, button)
                } else {
                    row.remove(&button);
                    let button = render(&key, &value);
                    row.append(&button);
                    (row, button)
                }
            } else {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                row.add_css_class("workload-row");
                let button = render(&key, &value);
                row.append(&button);
                self.rows.insert_child_after(&row, Some(&after));
                (row, button)
            };
            if row.prev_sibling().as_ref() != Some(&after) {
                self.rows.reorder_child_after(&row, Some(&after));
            }
            after = row.clone().upcast();
            rows.push((key.clone(), button.clone()));
            self.cached.insert(key, (value, row, button));
        }
        for (_, row, _) in previous.into_values() {
            self.rows.remove(&row);
        }
        self.empty.set_visible(rows.is_empty());
        let searching = self
            .list
            .search
            .root()
            .and_then(|window| window.focus())
            .is_some_and(|widget| widget.is_ancestor(&self.list.search));
        self.list
            .restore(rows, selected, focus, entering || (returning && !searching));
        if changed && active.is_some() && self.panes.back.get_visible() {
            self.panes.back.grab_focus();
        }
    }
}

fn rail_width(width: i32) -> i32 {
    (width * 18 / 100).clamp(230, 288)
}

impl AppWidgets {
    pub(super) fn reset_endpoint_filters(&mut self, view: &crate::sync::InventoryView) {
        if self.endpoint != view.endpoint {
            self.endpoint.clone_from(&view.endpoint);
            self.containers_list.search.set_text("");
            self.images_list.search.set_text("");
            self.builds_list.clear_search();
            self.networks_list.clear_search();
            self.volumes_list.clear_search();
        }
    }

    pub(super) fn restore_image_filter(&self, query: &str, usage: super::image_view::Usage) {
        self.images_list.search.set_text(query);
        self.image_usage.set_selected(usage as u32);
    }

    pub(super) fn set_count(
        &self,
        freshness: crate::domain::ResourceFreshness,
        matching: usize,
        total: usize,
        filtered: bool,
    ) {
        use crate::domain::ResourceFreshness;
        let count = match freshness {
            ResourceFreshness::Loading => "…".into(),
            ResourceFreshness::Unavailable => "—".into(),
            ResourceFreshness::Stale if total == 0 => "—".into(),
            _ if filtered => format!("{matching} of {total}"),
            _ => total.to_string(),
        };
        self.count.set_label(&count);
        self.count.set_tooltip_text(Some(match freshness {
            ResourceFreshness::Loading => "Loading inventory",
            ResourceFreshness::Unavailable => "Count unavailable",
            ResourceFreshness::Stale => "Last known count",
            ResourceFreshness::Refreshing => "Refreshing inventory",
            ResourceFreshness::Fresh if filtered => "Matching items of total",
            ResourceFreshness::Fresh => "Total items",
        }));
    }

    pub(super) fn image_controls(&self, page: MainPage, active: bool) {
        self.registry.tabs.set_visible(page == MainPage::Images);
        if page == MainPage::Images && active {
            self.toolbar.set_visible(false);
            self.count.set_visible(false);
        }
    }

    pub(super) fn update_navigation(&mut self, page: MainPage, details: bool) {
        self.containers_list.save_position();
        self.images_list.save_position();
        self.volumes_list.list.save_position();
        self.networks_list.list.save_position();
        self.builds_list.list.save_position();
        let inventory = !matches!(page, MainPage::Settings | MainPage::Overview);
        self.toolbar.set_visible(!page.is_split() && inventory);
        self.count.set_visible(inventory);
        self.settings
            .actions
            .set_visible(page == MainPage::Settings);
        for (target, nav) in [
            (MainPage::Settings, &self.settings_nav),
            (MainPage::Overview, &self.overview_nav),
        ] {
            if page == target {
                nav.add_css_class("suggested-action");
            } else {
                nav.remove_css_class("suggested-action");
            }
        }
        self.run_button.set_visible(page == MainPage::Containers);
        self.create_network.set_visible(page == MainPage::Networks);
        self.create_volume.set_visible(page == MainPage::Volumes);
        self.workload_filters
            .set_visible(page == MainPage::Containers);
        self.image_usage.set_visible(page == MainPage::Images);
        self.detail_refresh.set_visible(
            page != MainPage::Builds && (details || page.is_split() || page == MainPage::Overview),
        );
        self.breadcrumb.set_visible(!details);
        self.breadcrumb.set_label(page.title());
        self.heading.set_label(page.title());
        self.parent_link.set_label(page.title());
        self.parent_link.set_visible(details);
        self.resource_slash.set_visible(details);
        self.resource.set_visible(details);
        for (target, button, search) in [
            (
                MainPage::Containers,
                &self.containers_nav,
                &self.containers_list.search,
            ),
            (MainPage::Images, &self.images_nav, &self.images_list.search),
            (
                MainPage::Builds,
                &self.builds_nav,
                &self.builds_list.list.search,
            ),
            (
                MainPage::Volumes,
                &self.volumes_nav,
                &self.volumes_list.list.search,
            ),
            (
                MainPage::Networks,
                &self.networks_nav,
                &self.networks_list.list.search,
            ),
        ] {
            search.set_visible(target == page);
            if target == page {
                button.add_css_class("suggested-action");
            } else {
                button.remove_css_class("suggested-action");
            }
        }
    }
}

pub(super) struct EngineSummary {
    name: gtk::Label,
    workspace: gtk::Label,
    details: gtk::Label,
    status: gtk::Label,
    dots: [gtk::Label; 2],
}

impl EngineSummary {
    fn append_to(sidebar: &gtk::Box, navigation: &gtk::Box, settings: &gtk::Button) -> Self {
        let details = gtk::Label::new(None);
        details.set_xalign(0.0);
        details.set_wrap(true);
        details.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        details.set_max_width_chars(40);
        details.set_selectable(true);
        details.set_margin_all(10);
        let popover = gtk::Popover::new();
        let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
        body.append(&details);
        let open = gtk::Button::with_label("Open Settings");
        let target = settings.downgrade();
        let popup = popover.downgrade();
        open.connect_clicked(move |_| {
            if let Some(popover) = popup.upgrade() {
                popover.popdown();
            }
            if let Some(target) = target.upgrade() {
                target.emit_clicked();
            }
        });
        body.append(&open);
        popover.set_child(Some(&body));
        let menu = gtk::MenuButton::new();
        menu.set_popover(Some(&popover));
        menu.add_css_class("app-engine");
        menu.set_tooltip_text(Some("Show Engine connection details"));
        menu.update_property(&[gtk::accessible::Property::Label(
            "Engine connection details",
        )]);
        let summary = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let dots = [gtk::Label::new(Some("●")), gtk::Label::new(Some("●"))];
        summary.append(&dots[0]);
        let name = gtk::Label::new(Some("Local Engine"));
        name.set_hexpand(true);
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        name.set_max_width_chars(17);
        name.set_xalign(0.0);
        summary.append(&name);
        summary.append(&gtk::Image::from_icon_name(icon(
            "wr-collapse-symbolic",
            "pan-down-symbolic",
        )));
        menu.set_child(Some(&summary));
        sidebar.append(&menu);
        sidebar.append(navigation);

        let footer = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        footer.add_css_class("app-sidebar-status");
        settings.set_vexpand(true);
        settings.set_valign(gtk::Align::End);
        sidebar.append(settings);
        footer.append(&dots[1]);
        let status = gtk::Label::new(None);
        status.set_xalign(0.0);
        status.set_wrap(true);
        footer.append(&status);
        sidebar.append(&footer);
        let workspace = gtk::Label::new(None);
        workspace.set_max_width_chars(30);
        workspace.set_ellipsize(gtk::pango::EllipsizeMode::End);
        Self {
            name,
            workspace,
            details,
            status,
            dots,
        }
    }

    pub(super) fn update(&self, view: &crate::sync::InventoryView) {
        let (text, class) = match &view.connection {
            ConnectionState::Connecting => ("Connecting…", "status-transitioning"),
            ConnectionState::Connected(_) => ("Engine connected", "status-running"),
            ConnectionState::Disconnected(_) => ("Engine disconnected", "status-unhealthy"),
            ConnectionState::Reconnecting { .. } => ("Reconnecting…", "status-transitioning"),
        };
        let name = view.engine_name();
        self.name.set_label(&name);
        self.workspace
            .set_label(if view.remote() { &name } else { "Workspace" });
        let text_detail = super::settings_view::summary(view);
        self.workspace
            .set_tooltip_text(view.remote().then_some(text_detail.as_str()));
        self.details.set_label(&text_detail);
        self.status.set_label(text);
        for dot in &self.dots {
            dot.set_css_classes(&[class]);
        }
    }
}

fn nav_button(
    name: &str,
    symbol: &str,
    panel: &adw::Flap,
    sender: &ComponentSender<App>,
    message: fn() -> AppMsg,
) -> gtk::Button {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    row.append(&gtk::Image::from_icon_name(symbol));
    row.append(&gtk::Label::new(Some(name)));
    let button = gtk::Button::new();
    button.set_child(Some(&row));
    button.add_css_class("app-sidebar-nav");
    let input = sender.input_sender().clone();
    let panel = panel.downgrade();
    button.connect_clicked(move |_| {
        let _ = input.send(message());
        if let Some(panel) = panel.upgrade().filter(adw::Flap::is_folded) {
            panel.set_reveal_flap(false);
        }
    });
    button
}

fn setup_navigation(
    root: &adw::ApplicationWindow,
    split: &adw::Flap,
    rail: &gtk::ScrolledWindow,
    toggle: &gtk::Button,
    first: &gtk::Button,
) {
    // GNOME 43 predates OverlaySplitView. Size from the toplevel alone so that
    // child measurements cannot move the edge or change the breakpoint.
    let panel = split.clone();
    let rail = rail.clone();
    root.connect_realize(move |window| {
        if let Some(surface) = window.surface() {
            let rail = rail.clone();
            let panel = panel.clone();
            surface.connect_layout(move |_, width, _| {
                rail.set_width_request(rail_width(width));
                panel.set_fold_policy(if width < 1000 {
                    adw::FlapFoldPolicy::Always
                } else {
                    adw::FlapFoldPolicy::Never
                });
            });
        }
    });
    split
        .bind_property("folded", toggle, "visible")
        .sync_create()
        .build();
    split
        .bind_property("folded", split, "swipe-to-close")
        .sync_create()
        .build();
    let first_nav = first.downgrade();
    let opener = toggle.downgrade();
    split.connect_reveal_flap_notify(move |panel| {
        if panel.is_folded() {
            let target = if panel.reveals_flap() {
                &first_nav
            } else {
                // A resize can fold the sidebar while a row popover owns focus.
                // Return focus to the opener only when leaving the sidebar.
                if let Some(focus) = panel.root().and_then(|root| root.focus()) {
                    if panel.flap().is_some_and(|rail| !focus.is_ancestor(&rail)) {
                        return;
                    }
                }
                &opener
            };
            if let Some(button) = target.upgrade() {
                button.grab_focus();
            }
        }
    });
    let panel = split.downgrade();
    toggle.connect_clicked(move |_| {
        if let Some(panel) = panel.upgrade() {
            panel.set_reveal_flap(true);
        }
    });
    let keys = gtk::EventControllerKey::new();
    let panel = split.downgrade();
    let first = first.downgrade();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        if key == gtk::gdk::Key::F9 && modifiers.is_empty() {
            if let Some(panel) = panel.upgrade().filter(adw::Flap::is_folded) {
                panel.set_reveal_flap(!panel.reveals_flap());
            } else if let Some(button) = first.upgrade() {
                button.grab_focus();
            }
            return gtk::glib::Propagation::Stop;
        }
        gtk::glib::Propagation::Proceed
    });
    root.add_controller(keys);
}

// Keep both axes automatic. A wide inventory must scroll within its pane
// without raising the minimum width of the window or any sibling page.
fn page_scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .child(child)
        .hexpand(true)
        .vexpand(true)
        .build()
}

#[allow(clippy::too_many_lines)]
pub(super) fn build(
    root: adw::ApplicationWindow,
    sender: &ComponentSender<App>,
    store: crate::sync::InventoryStore,
) -> AppWidgets {
    let split = adw::Flap::new();
    split.add_css_class("app-shell");
    split.set_fold_policy(adw::FlapFoldPolicy::Never);
    let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 4);
    sidebar.add_css_class("app-sidebar");
    let brand = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    brand.add_css_class("app-sidebar-title");
    let mark = gtk::Image::from_icon_name(icon("wr-brand-symbolic", "view-grid-symbolic"));
    mark.add_css_class("app-mark");
    mark.set_pixel_size(34);
    brand.append(&mark);
    let title = gtk::Label::new(Some("Native Docker Desktop"));
    title.set_wrap(true);
    title.set_xalign(0.0);
    brand.append(&title);
    let brand_handle = gtk::WindowHandle::new();
    brand_handle.set_child(Some(&brand));
    sidebar.append(&brand_handle);
    let navigation = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let settings_nav = nav_button(
        "Settings",
        icon("wr-settings-symbolic", "preferences-system-symbolic"),
        &split,
        sender,
        || AppMsg::ShowSettings,
    );
    let engine = EngineSummary::append_to(&sidebar, &navigation, &settings_nav);
    let overview_nav = nav_button(
        "Overview",
        icon("wr-overview-symbolic", "view-grid-symbolic"),
        &split,
        sender,
        || AppMsg::ShowOverview,
    );
    let containers_nav = nav_button(
        "Containers",
        icon("wr-container-symbolic", "view-list-symbolic"),
        &split,
        sender,
        || AppMsg::ShowContainers,
    );
    let images_nav = nav_button(
        "Images",
        icon("wr-image-symbolic", "image-x-generic-symbolic"),
        &split,
        sender,
        || AppMsg::ShowImages,
    );
    let volumes_nav = nav_button(
        "Volumes",
        icon("wr-volume-symbolic", "drive-harddisk-symbolic"),
        &split,
        sender,
        || AppMsg::ShowVolumes,
    );
    let networks_nav = nav_button(
        "Networks",
        icon("wr-network-symbolic", "network-wired-symbolic"),
        &split,
        sender,
        || AppMsg::ShowNetworks,
    );
    navigation.append(&overview_nav);
    navigation.append(&containers_nav);
    navigation.append(&images_nav);
    navigation.append(&volumes_nav);
    navigation.append(&networks_nav);
    let builds_nav = nav_button(
        "Builds",
        icon("wr-build-symbolic", "applications-engineering-symbolic"),
        &split,
        sender,
        || AppMsg::ShowBuilds,
    );
    navigation.append(&builds_nav);
    let rail = gtk::ScrolledWindow::new();
    rail.set_width_request(230);
    rail.set_child(Some(&sidebar));
    rail.set_hexpand(false);
    split.set_flap(Some(&rail));

    let workspace = gtk::Box::new(gtk::Orientation::Vertical, 0);
    workspace.set_hexpand(true);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header.add_css_class("workspace-header");
    header.append(&gtk::WindowControls::new(gtk::PackType::Start));
    let toggle = gtk::Button::from_icon_name("open-menu-symbolic");
    toggle.add_css_class("flat");
    toggle.set_valign(gtk::Align::Center);
    toggle.set_tooltip_text(Some("Show navigation (F9)"));
    toggle.update_property(&[gtk::accessible::Property::Label("Show navigation")]);
    header.append(&toggle);
    setup_navigation(&root, &split, &rail, &toggle, &overview_nav);
    header.append(&engine.workspace);
    let slash = gtk::Label::new(Some("/"));
    slash.add_css_class("dim-label");
    header.append(&slash);
    let breadcrumb = gtk::Label::new(Some("Containers"));
    breadcrumb.set_ellipsize(gtk::pango::EllipsizeMode::End);
    breadcrumb.set_hexpand(true);
    breadcrumb.set_xalign(0.0);
    header.append(&breadcrumb);
    let parent_link = gtk::Button::new();
    parent_link.set_valign(gtk::Align::Center);
    parent_link.add_css_class("flat");
    parent_link.set_tooltip_text(Some("Back to list (Alt+Left)"));
    let back = sender.input_sender().clone();
    parent_link.connect_clicked(move |_| {
        let _ = back.send(AppMsg::Back);
    });
    header.append(&parent_link);
    let resource_slash = gtk::Label::new(Some("/"));
    resource_slash.add_css_class("dim-label");
    header.append(&resource_slash);
    let resource = gtk::Label::new(None);
    resource.set_ellipsize(gtk::pango::EllipsizeMode::End);
    resource.set_hexpand(true);
    resource.set_xalign(0.0);
    header.append(&resource);
    header.append(&super::search::button(
        root.upcast_ref(),
        store.clone(),
        sender,
    ));
    let keys = gtk::EventControllerKey::new();
    let link = parent_link.downgrade();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        if key == gtk::gdk::Key::Left && modifiers == gtk::gdk::ModifierType::ALT_MASK {
            if let Some(link) = link.upgrade().filter(WidgetExt::is_visible) {
                link.emit_clicked();
                return gtk::glib::Propagation::Stop;
            }
        }
        gtk::glib::Propagation::Proceed
    });
    root.add_controller(keys);
    let refresh_button = || {
        let refresh =
            gtk::Button::from_icon_name(icon("wr-refresh-symbolic", "view-refresh-symbolic"));
        refresh.set_tooltip_text(Some("Refresh Docker inventory"));
        refresh.update_property(&[gtk::accessible::Property::Label("Refresh Docker inventory")]);
        let input = sender.input_sender().clone();
        refresh.connect_clicked(move |_| {
            let _ = input.send(AppMsg::Refresh);
        });
        refresh.set_valign(gtk::Align::Center);
        refresh
    };
    let detail_refresh = refresh_button();
    detail_refresh.add_css_class("flat");
    header.append(&detail_refresh);
    header.append(&gtk::WindowControls::new(gtk::PackType::End));
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&header));
    workspace.append(&handle);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_all(24);
    content.set_hexpand(true);
    let page_controls = gtk::Box::new(gtk::Orientation::Vertical, 24);
    let title_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    page_controls.append(&title_row);
    let heading = gtk::Label::new(Some("Containers"));
    heading.set_xalign(0.0);
    heading.add_css_class("containers-page-title");
    title_row.append(&heading);
    let count = gtk::Label::new(None);
    count.set_valign(gtk::Align::Center);
    count.add_css_class("page-count");
    title_row.append(&count);
    let run_button = gtk::Button::with_label("Run container");
    run_button.add_css_class("suggested-action");
    run_button.set_hexpand(true);
    run_button.set_halign(gtk::Align::End);
    let input = sender.input_sender().clone();
    run_button.connect_clicked(move |_| {
        let _ = input.send(AppMsg::OpenRun(None));
    });
    title_row.append(&run_button);
    let create_network = super::network_view::create_button(&root, store.clone(), sender);
    title_row.append(&create_network);
    let create_volume = super::volume_view::create_button(&root, store, sender);
    title_row.append(&create_volume);
    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    page_controls.append(&toolbar);
    let containers_list = ListWidgets::new(
        MainPage::Containers,
        "Search containers or projects",
        &toolbar,
        sender,
    );
    let images_list = ListWidgets::new(MainPage::Images, "Search images", &toolbar, sender);
    containers_list.search.set_hexpand(false);
    let workload_filters = workload_filters(sender);
    toolbar.append(&workload_filters);
    images_list.search.set_hexpand(false);
    let image_usage = gtk::DropDown::from_strings(&["Usage", "In use", "Unused"]);
    image_usage.add_css_class("workload-filter");
    image_usage.set_hexpand(true);
    image_usage.set_halign(gtk::Align::Start);
    image_usage.update_property(&[gtk::accessible::Property::Label("Filter by image usage")]);
    let input = sender.input_sender().clone();
    image_usage.connect_selected_notify(move |dropdown| {
        use super::image_view::Usage;
        let _ = input.send(AppMsg::ImageUsageChanged(match dropdown.selected() {
            1 => Usage::Used,
            2 => Usage::Unused,
            _ => Usage::All,
        }));
    });
    toolbar.append(&image_usage);
    let refresh = refresh_button();
    refresh.add_css_class("page-refresh");
    toolbar.append(&refresh);
    content.append(&page_controls);

    let feedback = super::feedback::FeedbackView::append_to(&content, sender);

    let batch = super::bulk::Bar::append_to(&content, sender);
    let workloads = WorkloadView::new(&containers_list.scroll, sender);
    containers_list.scroll.set_child(Some(workloads.widget()));

    let project = ProjectView::new(sender);
    let inspection = InspectionView::new(sender);

    let images = ImagesView::new(&images_list.scroll);
    images_list.scroll.set_child(Some(images.widget()));

    let image_details = ImageDetailsView::new();
    let image_details_scroll = page_scroll(image_details.widget());

    let build_details = super::build_view::Details::new();
    let builds_list = SplitView::new(
        &root,
        MainPage::Builds,
        "Search builds",
        &build_details.root,
        sender,
    );
    let network_details = NetworkDetailsView::new();
    let networks_list = SplitView::new(
        &root,
        MainPage::Networks,
        "Search networks",
        network_details.widget(),
        sender,
    );
    let volume_details = VolumeDetailsView::new();
    let volumes_list = SplitView::new(
        &root,
        MainPage::Volumes,
        "Search volumes",
        volume_details.widget(),
        sender,
    );

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.set_hexpand(true);
    stack.add_named(&containers_list.scroll, Some("workloads"));
    let overview = OverviewView::new(&root, sender);
    stack.add_named(&page_scroll(&overview.root), Some("overview"));
    stack.add_named(&project.root, Some("project"));
    stack.add_named(inspection.widget(), Some("inspection"));
    let registry = super::registry_view::RegistryView::new(&images_list.scroll, sender);
    page_controls.insert_child_after(&registry.tabs, Some(&title_row));
    stack.add_named(&registry.stack, Some("images"));
    stack.add_named(&image_details_scroll, Some("image-details"));
    let builds = gtk::Box::new(gtk::Orientation::Vertical, 12);
    builds.append(&build_details.toolbar);
    builds.append(builds_list.widget());
    stack.add_named(&builds, Some("builds"));
    stack.add_named(networks_list.widget(), Some("networks"));
    stack.add_named(volumes_list.widget(), Some("volumes"));
    let settings = SettingsView::new(sender);
    title_row.append(&settings.actions);
    stack.add_named(&page_scroll(settings.widget()), Some("settings"));
    content.append(&stack);
    workspace.append(&content);
    split.set_content(Some(&workspace));
    root.set_content(Some(&split));

    AppWidgets {
        endpoint: None,
        metrics: super::workload_view::RowMonitor::new(&workloads, &project.services),
        window: root,
        engine,
        settings,
        settings_nav,
        overview,
        overview_nav,
        breadcrumb,
        feedback,
        detail_refresh,
        containers_nav,
        images_nav,
        networks_nav,
        builds_nav,
        builds_list,
        build_details,
        volumes_nav,
        page_controls,
        heading,
        count,
        parent_link,
        resource_slash,
        resource,
        workload_filters,
        image_usage,
        containers_list,
        images_list,
        networks_list,
        network_details,
        volumes_list,
        stack,
        batch,
        workloads,
        project,
        inspection,
        registry,
        images,
        image_details,
        run: None,
        run_button,
        create_network,
        create_volume,
        toolbar,
        volume_details,
        presented_removal: None,
        presented_project_deletion: None,
        presented_image_removal: None,
        presented_volume_removal: None,
    }
}

fn workload_filters(sender: &ComponentSender<App>) -> gtk::Box {
    let filters = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let status = gtk::DropDown::from_strings(&["All statuses", "Running", "Stopped"]);
    status.add_css_class("workload-filter");
    status.update_property(&[gtk::accessible::Property::Label(
        "Filter by container status",
    )]);
    let input = sender.input_sender().clone();
    status.connect_selected_notify(move |status| {
        let _ = input.send(AppMsg::WorkloadStatusChanged(match status.selected() {
            1 => WorkloadStatus::Running,
            2 => WorkloadStatus::Stopped,
            _ => WorkloadStatus::All,
        }));
    });
    filters.append(&status);
    let grouped = gtk::CheckButton::with_label("Group by project");
    grouped.add_css_class("workload-group");
    grouped.set_active(WorkloadMode::default() == WorkloadMode::Grouped);
    grouped.set_hexpand(true);
    grouped.set_halign(gtk::Align::End);
    grouped.set_margin_end(12);
    let input = sender.input_sender().clone();
    grouped.connect_toggled(move |check| {
        let mode = if check.is_active() {
            WorkloadMode::Grouped
        } else {
            WorkloadMode::Flat
        };
        let _ = input.send(AppMsg::WorkloadModeChanged(mode));
    });
    filters.append(&grouped);
    filters
}
