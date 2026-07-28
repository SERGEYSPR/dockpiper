use crate::{
    docker::{BollardGatewayFactory, EndpointEnvironment, EndpointSettings, SystemSocketProbe},
    domain::{ConnectionState, InventorySnapshot, ResourceFreshness},
    sync::{InventoryStore, InventoryView, SyncHandle, Synchronizer},
};
use relm4::gtk::prelude::*;
use relm4::{adw, gtk, prelude::*};
use std::sync::Arc;

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_target(false)
        .init();
    let app = RelmApp::new("io.github.native_docker_desktop");
    app.run::<App>(());
}

struct App {
    view: InventoryView,
    sync: SyncHandle,
    runtime: Arc<tokio::runtime::Runtime>,
}

#[derive(Debug)]
enum AppMsg {
    Refresh,
    StoreChanged(Box<InventoryView>),
}

#[relm4::component]
impl SimpleComponent for App {
    type Init = ();
    type Input = AppMsg;
    type Output = ();

    view! {
        adw::ApplicationWindow {
            set_title: Some("Native Docker Desktop"),
            set_default_size: (960, 640),

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,

                gtk::HeaderBar {
                    #[wrap(Some)]
                    set_title_widget = &gtk::Label {
                        set_label: "Native Docker Desktop",
                        add_css_class: "title-3",
                    },
                    pack_end = &gtk::Button {
                        set_label: "Refresh",
                        set_tooltip_text: Some("Refresh Docker inventory"),
                        connect_clicked => AppMsg::Refresh,
                    },
                },

                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_spacing: 16,
                    set_margin_all: 24,

                    gtk::Label {
                        #[watch]
                        set_label: &connection_text(&model.view.connection),
                        set_xalign: 0.0,
                        add_css_class: "title-4",
                        set_wrap: true,
                    },

                    gtk::Label {
                        #[watch]
                        set_label: &inventory_summary(&model.view.snapshot),
                        set_xalign: 0.0,
                        set_wrap: true,
                    },

                    gtk::Label {
                        set_label: "R1 is read-only. Workload grouping and lifecycle actions arrive in later roadmap slices.",
                        set_xalign: 0.0,
                        set_wrap: true,
                        add_css_class: "dim-label",
                    },
                },
            },
        }
    }

    fn init(
        (): Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("Tokio runtime creation must succeed"),
        );
        let store = InventoryStore::default();
        let view = store.current();
        let synchronizer = Synchronizer::new(
            store.clone(),
            Arc::new(BollardGatewayFactory::default()),
            EndpointEnvironment::from_process(),
            Arc::new(SystemSocketProbe),
        );
        let runtime_guard = runtime.enter();
        let sync = synchronizer.start(EndpointSettings::default());
        drop(runtime_guard);

        let mut updates = store.subscribe();
        let input_sender = sender.input_sender().clone();
        runtime.spawn(async move {
            while updates.changed().await.is_ok() {
                if input_sender
                    .send(AppMsg::StoreChanged(Box::new(updates.borrow().clone())))
                    .is_err()
                {
                    break;
                }
            }
        });

        let model = Self {
            view,
            sync,
            runtime,
        };
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, message: Self::Input, _: ComponentSender<Self>) {
        match message {
            AppMsg::Refresh => {
                let sync = self.sync.clone();
                self.runtime.spawn(async move { sync.refresh().await });
            }
            AppMsg::StoreChanged(view) => self.view = *view,
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.sync.cancel();
    }
}

fn connection_text(connection: &ConnectionState) -> String {
    match connection {
        ConnectionState::Connecting => "Connecting to local Docker Engine…".to_owned(),
        ConnectionState::Connected(info) => format!(
            "Connected to Docker {} (API {}) at {}",
            info.engine_version, info.api_version, info.endpoint_display
        ),
        ConnectionState::Reconnecting { attempt, .. } => {
            format!("Docker connection interrupted; reconnecting (attempt {attempt})…")
        }
        ConnectionState::Disconnected(error) => error.safe_message.to_string(),
    }
}

fn inventory_summary(snapshot: &InventorySnapshot) -> String {
    format!(
        "Containers: {} ({})\nImages: {} ({})\nVolumes: {} ({})\nNetworks: {} ({})",
        snapshot.containers.values.len(),
        freshness_text(snapshot.containers.freshness),
        snapshot.images.values.len(),
        freshness_text(snapshot.images.freshness),
        snapshot.volumes.values.len(),
        freshness_text(snapshot.volumes.freshness),
        snapshot.networks.values.len(),
        freshness_text(snapshot.networks.freshness),
    )
}

fn freshness_text(freshness: ResourceFreshness) -> &'static str {
    match freshness {
        ResourceFreshness::Loading => "loading",
        ResourceFreshness::Fresh => "current",
        ResourceFreshness::Refreshing => "refreshing",
        ResourceFreshness::Stale => "stale",
        ResourceFreshness::Unavailable => "unavailable",
    }
}
