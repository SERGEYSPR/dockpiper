use super::{App, AppMsg, Destination, MainPage};
use crate::domain::{
    ActionKind, ActionRequest, BulkAction, BulkSelection, ContainerId, ResourceCategoryKind,
};
use relm4::{ComponentSender, adw, adw::prelude::*, gtk};

#[derive(Debug)]
pub(super) enum Message {
    Select(Option<ContainerId>, bool),
    Review(BulkAction),
    Respond(bool),
}

#[derive(Default)]
pub(super) struct Batch {
    pub selection: BulkSelection,
    pub review: Option<ActionRequest>,
}

impl App {
    pub(super) fn reconcile_batch(&mut self) {
        if !matches!(self.destination, Destination::List(MainPage::Containers)) {
            self.batch.selection = BulkSelection::default();
            if self
                .batch
                .review
                .as_ref()
                .is_some_and(|r| r.action != ActionKind::Restart)
            {
                self.batch.review = None;
            }
            return;
        }
        let rows = self
            .workloads
            .filter(&self.containers.query, self.workload_status)
            .rows(self.workload_mode, &self.expanded_projects);
        self.batch.selection.reconcile(
            &rows,
            &self.in_flight,
            self.can_mutate(ResourceCategoryKind::Containers),
        );
    }

    pub(super) fn review_current(&self, request: &ActionRequest) -> bool {
        !request.targets.is_empty()
            && self.targets_available(&request.targets)
            && match request.action {
                ActionKind::Start => self.batch.selection.request(BulkAction::Start) == *request,
                ActionKind::Stop => self.batch.selection.request(BulkAction::Stop) == *request,
                ActionKind::Restart => request.targets.iter().all(|target| {
                    self.workloads
                        .projects
                        .iter()
                        .flat_map(|group| &group.members)
                        .chain(&self.workloads.standalone)
                        .any(|member| {
                            member.container.id == target.container_id
                                && member.display_name() == target.display_name
                                && member.can_restart()
                        })
                }),
                ActionKind::Remove => false,
            }
    }

    pub(super) fn update_batch(&mut self, message: Message, sender: &ComponentSender<Self>) {
        match message {
            Message::Select(id, active) if self.batch.review.is_none() => {
                self.batch.selection.select(id.as_ref(), active);
            }
            Message::Review(action) if !self.confirmation_pending() => {
                let request = self.batch.selection.request(action);
                if !request.targets.is_empty() && self.targets_available(&request.targets) {
                    self.batch.review = Some(request);
                }
            }
            Message::Respond(confirm) => {
                if let Some(request) = self.batch.review.take() {
                    if confirm && self.review_current(&request) {
                        if request.action != ActionKind::Restart {
                            self.batch.selection.select(None, false);
                        }
                        self.run_action(request, sender);
                    }
                }
            }
            _ => {}
        }
    }
}

pub(super) struct Check {
    pub widget: gtk::CheckButton,
    handler: gtk::glib::SignalHandlerId,
}

impl Check {
    pub fn new(id: Option<ContainerId>, sender: &ComponentSender<App>) -> Self {
        let widget = gtk::CheckButton::new();
        widget.set_valign(gtk::Align::Center);
        widget.add_css_class("workload-group");
        let input = sender.input_sender().clone();
        let handler = widget.connect_toggled(move |check| {
            let _ = input.send(AppMsg::Batch(Message::Select(
                id.clone(),
                check.is_active(),
            )));
        });
        Self { widget, handler }
    }

    pub fn update(&self, label: &str, active: bool, enabled: bool, mixed: bool) {
        self.widget
            .update_property(&[gtk::accessible::Property::Label(label)]);
        self.widget.set_tooltip_text(Some(label));
        self.widget.block_signal(&self.handler);
        self.widget.set_active(active);
        self.widget.set_inconsistent(mixed);
        self.widget.unblock_signal(&self.handler);
        self.widget.set_sensitive(enabled);
    }
}

pub(super) struct Bar {
    root: gtk::Box,
    summary: gtk::Label,
    buttons: [(BulkAction, &'static str, gtk::Button); 2],
    dialog: Option<adw::MessageDialog>,
}

impl Bar {
    pub fn append_to(content: &gtk::Box, sender: &ComponentSender<App>) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        root.add_css_class("result-banner");
        let summary = gtk::Label::new(None);
        summary.set_hexpand(true);
        summary.set_xalign(0.0);
        root.append(&summary);
        let buttons =
            [(BulkAction::Start, "Start"), (BulkAction::Stop, "Stop")].map(|(action, verb)| {
                let button = gtk::Button::new();
                let input = sender.input_sender().clone();
                button.connect_clicked(move |_| {
                    let _ = input.send(AppMsg::Batch(Message::Review(action)));
                });
                root.append(&button);
                (action, verb, button)
            });
        let clear = gtk::Button::with_label("Clear");
        let input = sender.input_sender().clone();
        clear.connect_clicked(move |_| {
            let _ = input.send(AppMsg::Batch(Message::Select(None, false)));
        });
        root.append(&clear);
        content.append(&root);
        Self {
            root,
            summary,
            buttons,
            dialog: None,
        }
    }

    pub fn update(
        &mut self,
        app: &App,
        window: &adw::ApplicationWindow,
        sender: &ComponentSender<App>,
    ) {
        let batch = &app.batch;
        let (count, _) = batch.selection.counts();
        self.root.set_visible(count > 0);
        self.summary.set_label(&format!("{count} selected"));
        for (action, verb, button) in &self.buttons {
            let available = batch.selection.count_for(*action);
            button.set_label(&format!("{verb} ({available})…"));
            button.set_sensitive(available > 0);
        }
        let Some(request) = &batch.review else {
            if let Some(dialog) = self.dialog.take() {
                dialog.close();
            }
            return;
        };
        let dialog = self.dialog.get_or_insert_with(|| {
            let verb = match request.action {
                ActionKind::Start => "Start",
                ActionKind::Stop => "Stop",
                ActionKind::Restart => "Restart",
                ActionKind::Remove => unreachable!("Removal uses a separate confirmation"),
            };
            let n = request.targets.len();
            let heading = format!("{verb} {n} container{}?", if n == 1 { "" } else { "s" });
            let dialog = adw::MessageDialog::new(Some(window), Some(&heading), None);
            let names = request
                .targets
                .iter()
                .map(|t| format!("{}\n{}", t.display_name, t.container_id))
                .collect::<Vec<_>>()
                .join("\n\n");
            let list = gtk::Label::builder()
                .label(&names)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::Char)
                .selectable(true)
                .xalign(0.0)
                .build();
            let attributes = gtk::pango::AttrList::new();
            attributes.insert(gtk::pango::AttrInt::new_insert_hyphens(false));
            list.set_attributes(Some(&attributes));
            let scroll = gtk::ScrolledWindow::builder()
                .child(&list)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .propagate_natural_height(true)
                .max_content_height(240)
                .build();
            dialog.set_extra_child(Some(&scroll));
            dialog.add_responses(&[("cancel", "Cancel"), ("apply", verb)]);
            dialog.set_default_response(Some("cancel"));
            dialog.set_close_response("cancel");
            dialog.set_response_appearance("apply", adw::ResponseAppearance::Suggested);
            let input = sender.input_sender().clone();
            dialog.connect_response(None, move |_, response| {
                let _ = input.send(AppMsg::Batch(Message::Respond(response == "apply")));
            });
            dialog.present();
            dialog
        });
        let current = app.review_current(request);
        dialog.set_response_enabled("apply", current);
        dialog.set_body(if current && request.action == ActionKind::Restart {
            "Restarting interrupts these running containers and their active connections. Docker allows 10 seconds for shutdown."
        } else if current {
            "Only these eligible containers will be affected."
        } else {
            "The inventory changed or is unavailable. Cancel and review the selection again."
        });
    }
}
