use super::State;
use crate::{
    app::image_view::format_size,
    docker::volume_files::{Entry, Kind},
};
use relm4::gtk::{
    self, gio,
    glib::{self, BoxedAnyObject},
    pango,
    prelude::*,
};
use std::rc::Weak;

struct Node {
    entry: Entry,
    children: Option<gio::ListStore>,
}

pub(super) fn store() -> gio::ListStore {
    gio::ListStore::new::<BoxedAnyObject>()
}

pub(super) fn model(root: &gio::ListStore) -> gtk::TreeListModel {
    gtk::TreeListModel::new(root.clone(), false, false, |object| {
        object
            .downcast_ref::<BoxedAnyObject>()
            .unwrap()
            .borrow::<Node>()
            .children
            .clone()
            .map(Cast::upcast)
    })
}

pub(super) fn populate(target: &gio::ListStore, files: &gio::ListStore, entries: Vec<Entry>) {
    let nodes: Vec<_> = entries
        .into_iter()
        .map(|entry| {
            let children = (entry.kind == Kind::Directory).then(store);
            BoxedAnyObject::new(Node { entry, children })
        })
        .collect();
    let regular: Vec<_> = nodes
        .iter()
        .filter(|n| n.borrow::<Node>().entry.kind == Kind::File)
        .cloned()
        .collect();
    files.extend_from_slice(&regular);
    target.extend_from_slice(&nodes);
}

pub(super) fn search(files: &gio::ListStore, query: &str) -> gtk::TreeListModel {
    let query = query.to_lowercase();
    let filter = gtk::CustomFilter::new(move |object| {
        object
            .downcast_ref::<BoxedAnyObject>()
            .unwrap()
            .borrow::<Node>()
            .entry
            .path
            .to_lowercase()
            .contains(&query)
    });
    let results = gtk::FilterListModel::new(Some(files.clone()), Some(filter));
    gtk::TreeListModel::new(results, false, false, |_| None)
}

pub(super) fn entry(row: &gtk::TreeListRow) -> Option<Entry> {
    let object = row.item()?.downcast::<BoxedAnyObject>().ok()?;
    Some(object.borrow::<Node>().entry.clone())
}

pub(super) fn folder(row: &gtk::TreeListRow) -> Option<gio::ListStore> {
    let object = row.item()?.downcast::<BoxedAnyObject>().ok()?;
    object.borrow::<Node>().children.clone()
}

pub(super) fn configure(view: &gtk::ColumnView, state: Weak<State>) {
    view.add_css_class("volume-tree");
    view.update_property(&[gtk::accessible::Property::Label("Volume files")]);
    view.set_single_click_activate(false);
    let name = column("Name", move |row, node| {
        let expander = gtk::TreeExpander::new();
        expander.set_list_row(Some(row));
        if node.kind == Kind::Directory {
            let weak = state.clone();
            row.connect_closure(
                "notify::expanded",
                false,
                glib::closure_local!(
                    #[watch]
                    expander,
                    move |row: gtk::TreeListRow, _: glib::ParamSpec| {
                        if expander.list_row().as_ref() == Some(&row)
                            && row.is_expanded()
                            && let Some(s) = weak.upgrade()
                        {
                            s.expand(&row);
                        }
                    }
                ),
            );
        }
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let icon = match node.kind {
            Kind::Directory => "folder-symbolic",
            Kind::File => "text-x-generic-symbolic",
            Kind::Other => "action-unavailable-symbolic",
        };
        content.append(&gtk::Image::from_icon_name(icon));
        let name = if row.depth() == 0 {
            &node.path
        } else {
            node.path.rsplit('/').next().unwrap_or_default()
        };
        let label = gtk::Label::new(Some(name));
        label.set_ellipsize(pango::EllipsizeMode::Middle);
        content.append(&label);
        expander.set_child(Some(&content));
        expander.set_tooltip_text(Some(&node.path));
        expander.upcast()
    });
    name.set_expand(true);
    name.set_resizable(true);
    view.append_column(&name);
    view.append_column(&column("Size", |_, node| {
        let size = if node.kind == Kind::File {
            format_size(i64::try_from(node.size).ok())
        } else {
            "—".into()
        };
        let label = gtk::Label::new(Some(&size));
        label.set_xalign(1.);
        label.upcast()
    }));
    view.append_column(&column("Modified (UTC)", |_, node| {
        let modified = chrono::DateTime::from_timestamp(node.modified, 0).map_or_else(
            || "—".into(),
            |date| date.format("%Y-%m-%d %H:%M").to_string(),
        );
        gtk::Label::new(Some(&modified)).upcast()
    }));
    view.append_column(&column("Mode", |_, node| {
        gtk::Label::new(Some(&format!("{:04o}", node.mode))).upcast()
    }));
}

fn column(
    title: &str,
    cell: impl Fn(&gtk::TreeListRow, &Entry) -> gtk::Widget + 'static,
) -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_bind(move |_, object| {
        let item = object.downcast_ref::<gtk::ListItem>().unwrap();
        let row = item.item().and_downcast::<gtk::TreeListRow>().unwrap();
        let object = row.item().and_downcast::<BoxedAnyObject>().unwrap();
        item.set_child(Some(&cell(&row, &object.borrow::<Node>().entry)));
    });
    factory.connect_unbind(|_, object| {
        object
            .downcast_ref::<gtk::ListItem>()
            .unwrap()
            .set_child(None::<&gtk::Widget>);
    });
    gtk::ColumnViewColumn::new(Some(title), Some(factory))
}
