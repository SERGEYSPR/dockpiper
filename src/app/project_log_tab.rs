use super::{App, AppMsg, log_console::LogConsole};
use crate::{
    domain::{
        ComposeProjectGroup, PROJECT_LOG_LIMIT, ProjectLogSelection, ProjectLogState, ProjectLogs,
    },
    sync::SyncHandle,
};
use relm4::{
    ComponentSender, gtk,
    gtk::{glib, prelude::*},
};
use std::{cell::RefCell, rc::Rc, time::Duration};
use tokio::sync::Notify;

pub(super) struct ProjectLogTab {
    console: Rc<RefCell<LogConsole>>,
    service: gtk::DropDown,
    services: Vec<String>,
    sources: gtk::MenuButton,
    search: Rc<Notify>,
    clear: Option<glib::SignalHandlerId>,
    generation: u64,
    observer: Option<(ProjectLogSelection, glib::JoinHandle<()>)>,
}

impl ProjectLogTab {
    pub(super) fn new(stack: &gtk::Stack, sender: &ComponentSender<App>) -> Self {
        let console = LogConsole::new();
        console.follow.set_active(true);
        let service = gtk::DropDown::from_strings(&["All services"]);
        service.update_property(&[gtk::accessible::Property::Label("Filter logs by service")]);
        service.set_width_request(148);
        console.toolbar.prepend(&service);
        let sources = gtk::MenuButton::builder().label("Sources").build();
        console.toolbar.append(&sources);
        stack.add_titled(&console.root, Some("logs"), "Logs");
        let input = sender.input_sender().clone();
        stack.connect_visible_child_name_notify(move |_| {
            let _ = input.send(AppMsg::ProjectLogsChanged);
        });
        let input = sender.input_sender().clone();
        service.connect_selected_notify(move |_| {
            let _ = input.send(AppMsg::ProjectLogsChanged);
        });
        let input = sender.input_sender().clone();
        console.follow.connect_active_notify(move |_| {
            let _ = input.send(AppMsg::ProjectLogsChanged);
        });
        let search = Rc::new(Notify::new());
        let wake = search.clone();
        console
            .search
            .connect_search_changed(move |_| wake.notify_one());
        Self {
            console: Rc::new(RefCell::new(console)),
            service,
            services: Vec::new(),
            sources,
            search,
            clear: None,
            generation: 0,
            observer: None,
        }
    }

    fn cancel(&mut self) {
        if let Some((_, task)) = self.observer.take() {
            task.abort();
        }
        if let Some(id) = self.clear.take() {
            self.console.borrow().clear.disconnect(id);
        }
        self.sources.set_popover(None::<&gtk::Popover>);
        self.sources.set_sensitive(false);
    }

    pub(super) fn stop(&mut self) {
        if self.observer.is_some() {
            self.cancel();
            let mut console = self.console.borrow_mut();
            console.reset();
            console.follow.set_active(true);
            self.service.set_selected(0);
        }
    }

    pub(super) fn update(&mut self, group: &ComposeProjectGroup, app: &App) {
        let connection = app.view.snapshot.generation;
        if self
            .observer
            .as_ref()
            .is_some_and(|(s, _)| s.connection != connection || s.project != group.key)
        {
            self.stop();
        }
        let services: Vec<_> = group
            .service_counts
            .keys()
            .map(|s| s.as_str().to_owned())
            .collect();
        if self.services != services {
            let previous = self
                .service
                .selected()
                .checked_sub(1)
                .and_then(|i| self.services.get(i as usize));
            let selected = services
                .iter()
                .position(|s| Some(s) == previous)
                .map_or(0, |i| u32::try_from(i + 1).unwrap_or(0));
            let model = gtk::StringList::new(&["All services"]);
            for name in &services {
                model.append(name);
            }
            self.service.set_model(Some(&model));
            self.service.set_selected(selected);
            self.services = services;
        }
        let service = self
            .service
            .selected()
            .checked_sub(1)
            .and_then(|i| self.services.get(i as usize))
            .cloned();
        self.service.set_tooltip_text(service.as_deref());
        let mut selection = ProjectLogSelection {
            connection,
            generation: self.generation,
            project: group.key.clone(),
            service,
            follow: self.console.borrow().follow.is_active(),
        };
        if self.observer.as_ref().is_some_and(|(s, _)| *s == selection) {
            return;
        }
        self.console.borrow_mut().remember_time();
        self.cancel();
        self.generation += 1;
        selection.generation = self.generation;
        let sync = app.sync.clone();
        let target = selection.clone();
        self.clear = Some(self.console.borrow().clear.connect_clicked(move |_| {
            let (sync, target) = (sync.clone(), target.clone());
            relm4::spawn_local(async move {
                sync.clear_project_logs(target).await;
            });
        }));
        let scope = selection.service.as_deref().unwrap_or("All services");
        self.console
            .borrow()
            .export
            .set_source(format!("Project {} · {scope}", selection.project.as_str()));
        let empty = ProjectLogs::new(selection.clone());
        let console = self.console.clone();
        render(&mut console.borrow_mut(), &empty, "Loading history…", false);
        let task = relm4::spawn_local(observe(
            app.sync.clone(),
            empty,
            console,
            self.sources.clone(),
            self.search.clone(),
        ));
        self.observer = Some((selection, task));
    }
}

impl Drop for ProjectLogTab {
    fn drop(&mut self) {
        if let Some((_, task)) = self.observer.take() {
            task.abort();
        }
    }
}

// The GLib task owns the only receiver. Aborting it releases all readers, even
// when the Engine is idle. No per-record messages queue up behind GTK redraws.
async fn observe(
    sync: SyncHandle,
    empty: ProjectLogs,
    console: Rc<RefCell<LogConsole>>,
    sources: gtk::MenuButton,
    search: Rc<Notify>,
) {
    let selection = empty.selection.clone();
    let mut updates = match sync.observe_project_logs(selection).await {
        Ok(updates) => updates,
        Err(error) => {
            console
                .borrow()
                .status(&error.safe_message, true, &empty.logs);
            return;
        }
    };
    let mut previous = None;
    let mut revision = 0;
    loop {
        let batch = updates.borrow_and_update().clone();
        if previous.as_ref() != Some(&batch.sources) {
            show_sources(&sources, &sync, &batch);
            previous = Some(batch.sources.clone());
        }
        if revision != batch.clear_revision {
            console.borrow_mut().clear_rows();
            revision = batch.clear_revision;
        }
        render(
            &mut console.borrow_mut(),
            &batch,
            &status(&batch),
            batch.incomplete(),
        );
        tokio::select! {
            result = updates.changed() => {
                if result.is_err() {
                    console.borrow().status("Stream ended · Incomplete output", true, &batch.logs);
                    break;
                }
            },
            () = search.notified() => {},
        }
        glib::timeout_future(Duration::from_millis(100)).await;
    }
}

fn render(console: &mut LogConsole, batch: &ProjectLogs, status: &str, incomplete: bool) {
    let query = console.search.text();
    console.render(&batch.logs, batch.selection.generation, &query, |i| {
        Some(&batch.source(i).label)
    });
    console.status(status, incomplete, &batch.logs);
}

fn status(batch: &ProjectLogs) -> String {
    use ProjectLogState::{Ended, Failed, Following, Loading, Skipped};
    let count = |state| batch.sources.values().filter(|s| s.state == state).count();
    let following = count(Following);
    let mut parts = vec![if following > 0 {
        format!("Live · {following} following")
    } else if count(Loading) > 0 {
        "Loading history…".into()
    } else if count(Ended) > 0 {
        "Stream ended".into()
    } else {
        "Historical".into()
    }];
    if batch.incomplete() {
        parts.push("Incomplete".into());
    }
    let skipped = count(Skipped);
    if skipped > 0 {
        parts.push(format!(
            "{skipped} skipped · Select a service to narrow coverage"
        ));
    }
    if batch
        .sources
        .values()
        .any(|s| matches!(s.state, Failed(_) | Ended))
    {
        parts.push("Retry failed or ended streams in Sources".into());
    } else if batch.interrupted {
        parts.push("Earlier stream interruption".into());
    }
    if batch.history_limited {
        parts.push("History limited to 500 records per source".into());
    }
    parts.join("  ·  ")
}

fn show_sources(button: &gtk::MenuButton, sync: &SyncHandle, batch: &ProjectLogs) {
    let popover = button.popover().unwrap_or_else(|| {
        let popover = gtk::Popover::new();
        popover.set_halign(gtk::Align::End);
        button.set_popover(Some(&popover));
        popover
    });
    let scroll = gtk::ScrolledWindow::builder()
        .width_request(350)
        .max_content_height(320)
        .propagate_natural_height(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 10);
    for source in batch.sources.values() {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let state = match &source.state {
            ProjectLogState::Loading => "Loading history".into(),
            ProjectLogState::Following => "Following".into(),
            ProjectLogState::Historical => "Historical".into(),
            ProjectLogState::Ended => "Stream ended".into(),
            ProjectLogState::Failed(message) => format!("Failed · {message}"),
            ProjectLogState::Skipped => format!("Skipped · Limit of {PROJECT_LOG_LIMIT} sources"),
        };
        let label = gtk::Label::new(Some(&format!("{}\n{state}", source.label)));
        label.set_xalign(0.);
        label.set_hexpand(true);
        label.set_wrap(true);
        label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        label.set_max_width_chars(40);
        label.set_tooltip_text(Some(source.id.as_str()));
        row.append(&label);
        if matches!(
            source.state,
            ProjectLogState::Failed(_) | ProjectLogState::Ended
        ) {
            let retry = gtk::Button::with_label("Retry");
            let selection = batch.selection.clone();
            let id = source.id.clone();
            let sync = sync.clone();
            retry.connect_clicked(move |_| {
                let (sync, selection, id) = (sync.clone(), selection.clone(), id.clone());
                relm4::spawn_local(async move {
                    sync.retry_project_log(selection, id).await;
                });
            });
            row.append(&retry);
        }
        rows.append(&row);
    }
    scroll.set_child(Some(&rows));
    popover.set_child(Some(&scroll));
    button.set_sensitive(!batch.sources.is_empty());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{ComposeProjectName, ContainerId, ProjectLogSource};

    #[test]
    fn coverage_remains_explicit_during_partial_failure_and_recovery() {
        let mut batch = ProjectLogs::new(ProjectLogSelection {
            connection: crate::domain::ConnectionGeneration::default(),
            generation: 1,
            project: ComposeProjectName::new("demo").unwrap(),
            service: None,
            follow: true,
        });
        for (name, state) in [
            ("api-1", ProjectLogState::Following),
            ("api-2", ProjectLogState::Failed("interrupted".into())),
            ("web-1", ProjectLogState::Skipped),
        ] {
            let id = ContainerId::new(name).unwrap();
            batch.sources.insert(
                id.clone(),
                ProjectLogSource {
                    id,
                    service: name.into(),
                    label: name.into(),
                    state,
                    running: true,
                },
            );
        }
        batch.interrupted = true;
        let message = status(&batch);
        for term in ["Live", "1 following", "Incomplete", "1 skipped", "Retry"] {
            assert!(message.contains(term));
        }
        for source in batch.sources.values_mut() {
            source.state = ProjectLogState::Following;
        }
        let message = status(&batch);
        assert!(message.contains("3 following"));
        assert!(message.contains("Earlier stream interruption"));
        assert!(!message.contains("Retry"));
    }
}
