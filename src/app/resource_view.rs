use relm4::gtk::{self, pango, prelude::*};

pub(super) fn clear(parent: &gtk::Box) {
    while let Some(child) = parent.first_child() {
        parent.remove(&child);
    }
}

pub(super) fn wrapped(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.);
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::WordChar);
    label.set_selectable(true);
    label
}

pub(super) fn append_field(grid: &gtk::Grid, index: i32, name: &str, value: Option<&str>) {
    let row = index * 2;
    let title = gtk::Label::new(Some(name));
    title.set_xalign(0.);
    title.set_width_chars(15);
    title.set_margin_end(12);
    title.add_css_class("heading");
    grid.attach(&title, 0, row, 1, 1);
    let value = wrapped(value.unwrap_or("Unavailable"));
    value.set_hexpand(true);
    value.set_margin_end(8);
    value.set_margin_top(10);
    value.set_margin_bottom(10);
    grid.attach(&value, 1, row, 1, 1);
    grid.attach(
        &gtk::Separator::new(gtk::Orientation::Horizontal),
        0,
        row + 1,
        3,
        1,
    );
}

pub(super) fn map_text(map: &std::collections::BTreeMap<String, String>) -> String {
    if map.is_empty() {
        "None".to_owned()
    } else {
        map.iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub(super) fn append_tabs(root: &gtk::Box, details: &gtk::Box, inspect: &gtk::Box) {
    let stack = gtk::Stack::new();
    stack.set_vhomogeneous(false);
    stack.add_titled(details, Some("details"), "Details");
    stack.add_titled(inspect, Some("inspect"), "Inspect");
    append_switcher(root, &stack);
}

pub(super) fn append_switcher(root: &gtk::Box, stack: &gtk::Stack) {
    let tabs = gtk::StackSwitcher::new();
    tabs.set_stack(Some(stack));
    tabs.set_halign(gtk::Align::Start);
    tabs.add_css_class("resource-tabs");
    root.append(&tabs);
    root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    root.append(stack);
}
