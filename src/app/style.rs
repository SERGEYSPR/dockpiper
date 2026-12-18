use crate::docker::Appearance;
use relm4::{adw, gtk};

pub(super) fn apply(appearance: Appearance) {
    adw::StyleManager::default().set_color_scheme(match appearance {
        Appearance::System => adw::ColorScheme::Default,
        Appearance::Light => adw::ColorScheme::ForceLight,
        Appearance::Dark => adw::ColorScheme::ForceDark,
    });
}

pub(super) fn install() {
    let display = gtk::gdk::Display::default().expect("GTK display available at startup");
    if let Err(error) = gtk::gio::resources_register_include!("icons.gresource") {
        tracing::warn!(%error, "Using system icons");
    }
    gtk::IconTheme::for_display(&display).add_resource_path("/native-docker-desktop/icons");

    let manager = adw::StyleManager::default();
    let provider = gtk::CssProvider::new();
    load(&manager, &provider);
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let dark_provider = provider.clone();
    manager.connect_dark_notify(move |manager| load(manager, &dark_provider));
    manager.connect_high_contrast_notify(move |manager| load(manager, &provider));
}

fn load(manager: &adw::StyleManager, provider: &gtk::CssProvider) {
    let palette = if manager.is_high_contrast() {
        include_str!("contrast.css")
    } else if manager.is_dark() {
        include_str!("dark.css")
    } else {
        include_str!("light.css")
    };
    provider.load_from_data(&format!("{}\n{palette}", include_str!("style.css")));
}

pub(super) fn icon(local: &'static str, fallback: &'static str) -> &'static str {
    let display = gtk::gdk::Display::default().expect("GTK display available");
    if gtk::IconTheme::for_display(&display).has_icon(local) {
        local
    } else {
        fallback
    }
}
