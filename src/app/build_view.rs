use super::{
    App, AppMsg, AppWidgets,
    log_console::output_view,
    resource_view::{append_field, append_switcher, clear, wrapped},
};
use crate::domain::{
    ConnectionState, ResourceFreshness,
    builds::{Attempt, LIMIT, Outcome, Record},
};
use relm4::{
    ComponentSender,
    gtk::{self, prelude::*},
};
use std::time::Duration;

#[derive(Eq, PartialEq)]
pub(super) struct Row {
    tag: String,
    time: String,
    status: &'static str,
    duration: String,
}

fn duration(elapsed: Duration) -> String {
    format!("{:.2}s", elapsed.as_secs_f64())
}

fn row(id: Attempt, data: &Row, sender: &ComponentSender<App>) -> gtk::Button {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let status = gtk::Label::new(Some(data.status));
    status.add_css_class("caption");
    if data.status == "Success" {
        status.add_css_class("success");
    }
    if data.status == "Failed" {
        status.add_css_class("error");
    }
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    let title = gtk::Label::new(Some(&data.tag));
    title.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    title.set_xalign(0.);
    title.add_css_class("resource-name");
    text.append(&title);
    let meta = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    meta.append(&status);
    let when = gtk::Label::new(Some(&format!("#{} · {}", id.1, data.time)));
    when.add_css_class("caption");
    when.add_css_class("dim-label");
    when.set_ellipsize(gtk::pango::EllipsizeMode::End);
    meta.append(&when);
    text.append(&meta);
    line.append(&text);
    line.append(&gtk::Label::new(Some(&data.duration)));
    let button = gtk::Button::new();
    button.add_css_class("flat");
    button.set_hexpand(true);
    button.set_child(Some(&line));
    let hint = format!(
        "Inspect build {} #{} · {} · {}",
        data.tag, id.1, data.status, data.duration
    );
    button.set_tooltip_text(Some(&hint));
    button.update_property(&[gtk::accessible::Property::Label(&hint)]);
    let input = sender.input_sender().clone();
    button.connect_clicked(move |_| {
        let _ = input.send(AppMsg::SelectBuild(id));
    });
    button
}

pub(super) fn update(
    app: &App,
    widgets: &mut AppWidgets,
    entering: bool,
    sender: &ComponentSender<App>,
) {
    let records = app.build_history.records();
    let visible: Vec<_> = records
        .iter()
        .filter(|r| r.matches(&app.builds.query))
        .collect();
    let active = visible
        .iter()
        .copied()
        .find(|r| Some(r.id) == app.builds.selected);
    let available = matches!(app.view.connection, ConnectionState::Connected(_));
    let empty = if !records.is_empty() {
        "No matching builds."
    } else if available {
        "No builds in this session. Only builds started in this app appear here."
    } else {
        "Build history unavailable. Connect to the Engine to start a session."
    };
    let freshness = if available || !records.is_empty() {
        ResourceFreshness::Fresh
    } else {
        ResourceFreshness::Unavailable
    };
    widgets.set_count(
        freshness,
        visible.len(),
        records.len(),
        !app.builds.query.trim().is_empty(),
    );
    if app.builds.query.is_empty() {
        widgets.builds_list.clear_search();
    }
    widgets.build_details.show(active, app, sender);
    widgets.builds_list.update(
        visible.into_iter().map(|r| {
            (
                r.id,
                Row {
                    tag: r.tag.clone(),
                    time: chrono::DateTime::<chrono::Utc>::from(r.started)
                        .format("%H:%M UTC")
                        .to_string(),
                    status: r.status(),
                    duration: if r.outcome.is_some() {
                        duration(r.elapsed)
                    } else {
                        String::new()
                    },
                },
            )
        }),
        |id, data| row(*id, data, sender),
        active.map(|r| &r.id),
        active.map(|r| &r.id),
        empty,
        entering,
    );
}

pub(super) struct Details {
    pub root: gtk::Box,
    pub toolbar: gtk::Box,
    actions: Option<(
        crate::domain::ConnectionGeneration,
        bool,
        Option<Attempt>,
        String,
    )>,
    live: Option<gtk::TextView>,
    rendered: Option<(Attempt, bool)>,
}

impl Details {
    pub fn new() -> Self {
        Self {
            root: gtk::Box::new(gtk::Orientation::Vertical, 12),
            toolbar: gtk::Box::new(gtk::Orientation::Horizontal, 10),
            actions: None,
            live: None,
            rendered: None,
        }
    }

    pub(super) fn discard_output(&mut self) {
        if self.rendered.take().is_some() {
            clear(&self.root);
            self.live = None;
        }
    }

    fn show(&mut self, record: Option<&Record>, app: &App, sender: &ComponentSender<App>) {
        self.actions(record, app, sender);
        let key = record.map(|r| (r.id, r.outcome.is_some()));
        if self.rendered == key && self.root.first_child().is_some() {
            if let (Some(text), Some(r)) = (&self.live, record) {
                let buffer = text.buffer();
                if usize::try_from(buffer.char_count()).ok() != Some(r.output.chars().count()) {
                    buffer.set_text(&r.output);
                    text.scroll_to_iter(&mut buffer.end_iter(), 0., false, 0., 0.);
                }
            }
            return;
        }
        self.live = None;
        self.rendered = key;
        clear(&self.root);
        let scope = wrapped(&format!(
            "This app · Current connection · Last {LIMIT} attempts"
        ));
        scope.add_css_class("dim-label");
        let Some(record) = record else {
            let prompt = gtk::Label::new(Some("Select a build to view its steps and output."));
            prompt.set_vexpand(true);
            prompt.set_wrap(true);
            prompt.add_css_class("dim-label");
            self.root.append(&prompt);
            self.root.append(&scope);
            return;
        };
        let title = wrapped(&record.tag);
        title.add_css_class("containers-page-title");
        self.root.append(&title);
        let Some(outcome) = &record.outcome else {
            self.running(record, sender);
            return;
        };
        let summary = wrapped(&format!(
            "{}   ·   {}   ·   {}   ·   #{}",
            record.status(),
            duration(record.elapsed),
            record.platform,
            record.id.1
        ));
        summary.add_css_class("heading");
        if *outcome == Outcome::Failed {
            summary.add_css_class("error");
        }
        if matches!(outcome, Outcome::Success(_)) {
            summary.add_css_class("success");
        }
        self.root.append(&summary);
        if *outcome == Outcome::Canceled {
            self.root.append(&wrapped(
                "Layers or a completed tag may remain. Check local images.",
            ));
        }
        if *outcome == Outcome::Unavailable {
            self.root.append(&wrapped(
                "The result could not be verified. Check Logs and local images.",
            ));
        }
        if record.truncated {
            self.root.append(&wrapped(
                "Output truncated. Later steps and their status may be missing.",
            ));
        }
        let stack = gtk::Stack::new();
        stack.set_vhomogeneous(false);
        stack.add_titled(&steps(record), Some("steps"), "Steps");
        stack.add_titled(
            &console("Build output", &record.output, 300),
            Some("logs"),
            "Logs",
        );
        let inspect = gtk::Grid::new();
        let start = chrono::DateTime::<chrono::Utc>::from(record.started)
            .format("%F %T UTC")
            .to_string();
        append_field(&inspect, 0, "Started", Some(&start));
        append_field(&inspect, 1, "Platform", Some(&record.platform));
        append_field(
            &inspect,
            2,
            "Image ID",
            match outcome {
                Outcome::Success(id) => Some(id.as_str()),
                _ => None,
            },
        );
        append_field(
            &inspect,
            3,
            "Timing",
            Some(
                "Elapsed between Engine messages observed by the app. Cache hits are marked only when reported.",
            ),
        );
        stack.add_titled(&inspect, Some("inspect"), "Inspect");
        append_switcher(&self.root, &stack);
        self.root.append(&scope);
    }
    fn actions(&mut self, record: Option<&Record>, app: &App, sender: &ComponentSender<App>) {
        let previous = record.filter(|r| r.outcome.is_some());
        let actions = (
            app.view.snapshot.generation,
            app.can_write_image(),
            previous.map(|r| r.id),
            app.build_notice.clone(),
        );
        if self.actions.as_ref() != Some(&actions) {
            self.actions = Some(actions);
            clear(&self.toolbar);
            let start = super::build_form::button(app, sender, None);
            start.add_css_class("suggested-action");
            self.toolbar.append(&start);
            if let Some(r) = previous {
                self.toolbar
                    .append(&super::build_form::button(app, sender, Some(&r.tag)));
            }
            if !app.build_notice.is_empty() {
                self.toolbar.append(&wrapped(&app.build_notice));
            }
        }
    }
    fn running(&mut self, record: &Record, sender: &ComponentSender<App>) {
        self.root.append(&wrapped(&format!(
            "Running   ·   {}   ·   #{}",
            record.platform, record.id.1
        )));
        let cancel = gtk::Button::with_label("Cancel build");
        cancel.set_halign(gtk::Align::Start);
        let input = sender.input_sender().clone();
        let id = record.id;
        cancel.connect_clicked(move |button| {
            button.set_sensitive(false);
            button.set_label("Canceling…");
            let _ = input.send(AppMsg::Build(super::build_form::Message::Cancel(id)));
        });
        self.root.append(&cancel);
        let text = output_view("Live build output");
        text.set_wrap_mode(gtk::WrapMode::WordChar);
        text.buffer().set_text(&record.output);
        self.root.append(
            &gtk::ScrolledWindow::builder()
                .child(&text)
                .min_content_height(300)
                .build(),
        );
        self.live = Some(text);
    }
}

fn steps(record: &Record) -> gtk::Box {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 6);
    if record.steps.is_empty() {
        list.append(&wrapped(
            "Step details unavailable. Check Logs for Engine output.",
        ));
    }
    for (index, step) in record.steps.iter().enumerate() {
        let expander = gtk::Expander::new(None);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let name = gtk::Label::new(Some(&step.instruction));
        name.set_xalign(0.);
        name.set_hexpand(true);
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        name.set_tooltip_text(Some(&step.instruction));
        name.add_css_class("monospace");
        name.add_css_class("heading");
        line.append(&name);
        line.append(&gtk::Label::new(Some(&duration(step.elapsed))));
        if step.cached {
            let cached = gtk::Label::new(Some("Cached"));
            cached.add_css_class("caption");
            line.append(&cached);
        }
        let final_step = index + 1 == record.steps.len();
        if final_step && !record.truncated && record.outcome == Some(Outcome::Failed) {
            let failed = gtk::Label::new(Some("Failed"));
            failed.add_css_class("error");
            line.append(&failed);
            expander.set_expanded(true);
        }
        line.set_height_request(32);
        expander.set_label_widget(Some(&line));
        expander.set_child(Some(&console(
            "Step output",
            record.step_output(index).unwrap_or_default(),
            100,
        )));
        list.append(&expander);
        list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    }
    list
}

fn console(name: &str, output: &str, height: i32) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    panel.add_css_class("log-console");
    let text = output_view(name);
    text.buffer().set_text(if output.is_empty() {
        "Engine output unavailable."
    } else {
        output
    });
    text.set_wrap_mode(gtk::WrapMode::WordChar);
    panel.append(
        &gtk::ScrolledWindow::builder()
            .child(&text)
            .min_content_height(height)
            .build(),
    );
    panel
}
