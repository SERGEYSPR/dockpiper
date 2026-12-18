use super::style::icon;
use relm4::gtk::{self, prelude::*};

/// Keep the action column stable when the primary command changes or is busy.
pub(super) struct RowActions {
    pub root: gtk::Box,
    pub primary: gtk::Button,
    spinner: gtk::Spinner,
    menu: gtk::MenuButton,
    items: gtk::Box,
    hint: gtk::Label,
}

impl RowActions {
    pub fn new(target: &str) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        root.set_valign(gtk::Align::Center);
        root.add_css_class("row-actions");
        let primary = gtk::Button::new();
        primary.add_css_class("row-primary");
        // A fast Engine can swap Start for Stop between the two releases.
        let guard = gtk::GestureClick::new();
        guard.set_propagation_phase(gtk::PropagationPhase::Capture);
        guard.connect_pressed(|gesture, count, _, _| {
            if count > 1 {
                gesture.set_state(gtk::EventSequenceState::Claimed);
            }
        });
        primary.add_controller(guard);
        let spinner = gtk::Spinner::new();
        let menu = gtk::MenuButton::new();
        menu.set_icon_name(icon("wr-more-symbolic", "view-more-symbolic"));
        menu.set_has_frame(false);
        let name = format!("More actions for {target}");
        menu.set_tooltip_text(Some(&name));
        menu.update_property(&[gtk::accessible::Property::Label(&name)]);
        let popover = gtk::Popover::new();
        popover.set_accessible_role(gtk::AccessibleRole::Menu);
        popover.set_has_arrow(false);
        popover.set_halign(gtk::Align::End);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.add_css_class("row-menu");
        let items = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&items);
        let hint = gtk::Label::new(None);
        hint.set_wrap(true);
        hint.set_width_chars(28);
        hint.set_max_width_chars(28);
        hint.set_xalign(0.0);
        hint.add_css_class("workload-secondary");
        hint.set_visible(false);
        content.append(&hint);
        popover.set_child(Some(&content));
        menu.set_popover(Some(&popover));
        root.append(&primary);
        root.append(&menu);
        Self {
            root,
            primary,
            spinner,
            menu,
            items,
            hint,
        }
    }

    pub fn set_primary(&self, image: &str, name: &str, busy: bool, enabled: bool) {
        self.spinner.set_spinning(busy);
        if busy {
            self.primary.set_child(Some(&self.spinner));
        } else {
            self.primary.set_icon_name(image);
        }
        self.primary.set_sensitive(enabled && !busy);
        self.primary.set_tooltip_text(Some(name));
        self.primary
            .update_property(&[gtk::accessible::Property::Label(name)]);
    }

    pub fn set_hint(&self, reason: Option<&str>) {
        self.hint.set_visible(reason.is_some());
        self.hint.set_label(reason.unwrap_or_default());
    }

    pub fn item(&self, image: &str, text: &str, name: &str) -> gtk::Button {
        let button = gtk::Button::new();
        button.set_has_frame(false);
        button.set_accessible_role(gtk::AccessibleRole::MenuItem);
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.append(&gtk::Image::from_icon_name(image));
        row.append(&gtk::Label::new(Some(text)));
        button.set_child(Some(&row));
        let menu = self.menu.downgrade();
        button.connect_clicked(move |_| {
            if let Some(menu) = menu.upgrade() {
                menu.popdown();
                menu.grab_focus();
            }
        });
        self.items.append(&button);
        button
    }

    pub fn removal(&self, text: &str, name: &str) -> gtk::Button {
        let button = self.item(icon("wr-trash-symbolic", "user-trash-symbolic"), text, name);
        button.add_css_class("row-removal");
        button
    }
}
