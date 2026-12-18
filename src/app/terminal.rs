use super::{App, InspectionState, InspectionTab};
use crate::{
    docker::terminal::{Event, Session, Size},
    domain::{ConnectionGeneration, ResourceCategoryKind},
};
use relm4::gtk::{self, gdk, glib, prelude::*};
use std::{cell::RefCell, num::NonZeroU16, rc::Rc, time::Duration};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

struct Live {
    input: mpsc::Sender<Vec<u8>>,
    size: watch::Sender<Size>,
    events: mpsc::Receiver<Event>,
    parser: vt100::Parser,
    cancel: CancellationToken,
    timer: Option<glib::SourceId>,
    ready: bool,
}
impl Drop for Live {
    fn drop(&mut self) {
        self.cancel.cancel();
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
    }
}

struct Console {
    view: gtk::TextView,
    status: gtk::Label,
    button: gtk::Button,
    session: RefCell<Option<Live>>,
}

pub(super) struct Terminal {
    console: Rc<Console>,
    target: gtk::Label,
    open: Option<(ConnectionGeneration, u64, glib::SignalHandlerId)>,
}

impl Terminal {
    pub(super) fn new(stack: &gtk::Stack) -> Self {
        let page = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let target = gtk::Label::new(None);
        target.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        target.set_xalign(0.0);
        target.set_hexpand(true);
        target.add_css_class("heading");
        row.append(&target);
        let button = gtk::Button::with_label("Open terminal");
        button.add_css_class("suggested-action");
        row.append(&button);
        page.append(&row);
        let status = gtk::Label::new(None);
        status.set_xalign(0.0);
        status.set_wrap(true);
        page.append(&status);
        let view = gtk::TextView::builder()
            .monospace(true)
            .editable(false)
            .cursor_visible(false)
            .top_margin(12)
            .bottom_margin(12)
            .left_margin(12)
            .right_margin(12)
            .build();
        view.buffer().set_enable_undo(false);
        view.update_property(&[gtk::accessible::Property::Label(
            "Interactive container terminal",
        )]);
        let frame = gtk::ScrolledWindow::new();
        frame.set_policy(gtk::PolicyType::External, gtk::PolicyType::External);
        frame.set_vexpand(true);
        frame.add_css_class("log-console");
        frame.set_child(Some(&view));
        page.append(&frame);
        stack.add_titled(&page, Some("terminal"), "Terminal");
        let console = Rc::new(Console {
            view,
            button,
            status,
            session: RefCell::new(None),
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(&console);
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(console) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let live = console.session.borrow();
            let Some(session) = live.as_ref() else {
                return glib::Propagation::Proceed;
            };
            if state.contains(gdk::ModifierType::SHIFT_MASK) && key == gdk::Key::ISO_Left_Tab {
                console.button.grab_focus();
                return glib::Propagation::Stop;
            }
            let Some(bytes) = encode(key, state) else {
                return glib::Propagation::Proceed;
            };
            if session.ready && session.input.try_send(bytes).is_err() {
                drop(live);
                console.close("Input interrupted. Session closed.");
            }
            glib::Propagation::Stop
        });
        console.view.add_controller(keys);
        Self {
            console,
            target,
            open: None,
        }
    }

    pub(super) fn clear(&mut self) {
        if let Some((_, _, handler)) = self.open.take() {
            self.console.button.disconnect(handler);
        }
        if self.console.session.borrow().is_some() || !self.target.text().is_empty() {
            self.console.close("");
        }
        self.target.set_label("");
        self.target.set_tooltip_text(None);
    }

    pub(super) fn update(&mut self, app: &App, inspection: &InspectionState, busy: bool) {
        let generation = app.view.snapshot.generation;
        let page = inspection.page_generation;
        let eligible = inspection.active_tab == InspectionTab::Terminal
            && inspection.running
            && !busy
            && app.can_mutate(ResourceCategoryKind::Containers);
        // Engine emits an event for exec creation and start. Keep the
        // existing session while that inventory refresh is in flight.
        let refreshing = inspection.active_tab == InspectionTab::Terminal
            && inspection.running
            && !busy
            && matches!(
                app.view.connection,
                crate::domain::ConnectionState::Connected(_)
            )
            && app.view.snapshot.containers.freshness
                == crate::domain::ResourceFreshness::Refreshing;
        if (eligible || refreshing)
            && self
                .open
                .as_ref()
                .is_some_and(|(g, p, _)| (*g, *p) == (generation, page))
        {
            self.console
                .button
                .set_sensitive(eligible || self.console.session.borrow().is_some());
            return;
        }
        self.clear();
        if inspection.active_tab != InspectionTab::Terminal {
            return;
        }
        let id = inspection.selection.container_id.clone();
        let shell = app.settings.saved.shell;
        self.target.set_label(&format!(
            "{}  ·  {}  ·  {}",
            app.view.engine_name(),
            id.display_short(),
            shell.path()
        ));
        self.target.set_tooltip_text(Some(id.as_str()));
        self.console.button.set_sensitive(eligible);
        if !eligible {
            let reason = if !matches!(
                app.view.connection,
                crate::domain::ConnectionState::Connected(_)
            ) {
                "Engine disconnected. The shell may still be running in the container."
            } else if !inspection.running {
                "Start this container before opening a terminal."
            } else {
                "Wait for the current operation or refresh the container list."
            };
            self.console.status.set_label(reason);
            return;
        }
        self.console.status.set_label("Runs as the container’s configured user. Commands can change data. Leaving this tab closes the session.");
        let sync = app.sync.for_generation(generation);
        let runtime = app.runtime.handle().clone();
        let weak = Rc::downgrade(&self.console);
        let handler = self.console.button.connect_clicked(move |_| {
            let Some(console) = weak.upgrade() else {
                return;
            };
            if console.session.borrow().is_some() {
                console.close("Session closed. Processes that ignore EOF may continue.");
                return;
            }
            let session = console.open(shell);
            let sync = sync.clone();
            let id = id.clone();
            runtime.spawn(async move {
                sync.terminal(id, session).await;
            });
        });
        self.open = Some((generation, page, handler));
    }
}

impl Console {
    fn dimensions(&self) -> (NonZeroU16, NonZeroU16) {
        let (width, height) = self.view.create_pango_layout(Some("M")).pixel_size();
        let cells = |space: i32, cell: i32, max: i32| {
            let count = ((space - 24) / cell.max(1)).clamp(2, max);
            NonZeroU16::new(u16::try_from(count).unwrap()).expect("at least two cells")
        };
        (
            cells(self.view.height(), height, 120),
            cells(self.view.width(), width, 320),
        )
    }

    fn open(self: &Rc<Self>, shell: crate::docker::terminal::Shell) -> Session {
        let (rows, cols) = self.dimensions();
        let (keyboard, input) = mpsc::channel(128);
        let (resize, size) = watch::channel((rows.get(), cols.get()));
        let (events, display) = mpsc::channel(16);
        let cancel = CancellationToken::new();
        let weak = Rc::downgrade(self);
        let timer = glib::timeout_add_local(Duration::from_millis(32), move || {
            if let Some(console) = weak.upgrade() {
                console.poll();
            }
            glib::ControlFlow::Continue
        });
        self.session.replace(Some(Live {
            input: keyboard,
            size: resize,
            events: display,
            parser: vt100::Parser::new(rows, cols, 0),
            cancel: cancel.clone(),
            timer: Some(timer),
            ready: false,
        }));
        self.button.set_label("Close terminal");
        self.button.remove_css_class("suggested-action");
        self.status
            .set_label("Verifying container and starting shell…");
        self.view.grab_focus();
        Session {
            shell,
            size,
            input,
            events,
            cancel,
        }
    }

    fn close(&self, reason: &str) {
        self.session.take();
        self.view.buffer().set_text("");
        self.view.set_cursor_visible(false);
        self.status.set_label(reason);
        self.button.set_label("Open terminal");
        self.button.add_css_class("suggested-action");
    }

    fn poll(&self) {
        let mut current = self.session.borrow_mut();
        let Some(live) = current.as_mut() else { return };
        let (rows, cols) = self.dimensions();
        let mut changed = live.parser.screen().size() != (rows, cols);
        if changed {
            live.parser.set_size(rows, cols);
            live.size.send_replace((rows.get(), cols.get()));
        }
        for _ in 0..8 {
            match live.events.try_recv() {
                Ok(Event::Ready) => {
                    live.ready = true;
                    self.status.set_label("Connected   ·   Shift+Tab to reach Close terminal   ·   Leaving this tab ends the session");
                }
                Ok(Event::Output(bytes)) => {
                    live.parser.process(&bytes);
                    changed = true;
                }
                Err(mpsc::error::TryRecvError::Empty) => break,
                other => {
                    drop(current);
                    if let Ok(Event::Exited(code)) = other {
                        self.close(&format!("Shell exited with status {code}."));
                    } else {
                        self.close("Terminal unavailable. Check the connection, exec permissions and installed shell.");
                    }
                    self.button.grab_focus();
                    return;
                }
            }
        }
        if changed {
            let screen = live.parser.screen();
            let cols = cols.get();
            let (row, col) = screen.cursor_position();
            let text = screen.rows(0, cols).collect::<Vec<_>>().join("\n");
            let buffer = self.view.buffer();
            buffer.set_text(&text);
            if let Some(mut position) = buffer.iter_at_line(i32::from(row)) {
                let offset = screen
                    .rows(0, col.min(cols))
                    .nth(usize::from(row))
                    .map_or(0, |s| s.chars().count());
                position.forward_chars(i32::try_from(offset).unwrap());
                buffer.place_cursor(&position);
            }
            self.view.set_cursor_visible(!screen.hide_cursor());
        }
    }
}

fn encode(key: gdk::Key, state: gdk::ModifierType) -> Option<Vec<u8>> {
    use gdk::Key;
    let bytes = match key {
        Key::Return | Key::KP_Enter => "\r",
        Key::BackSpace => "\x7f",
        Key::Escape => "\x1b",
        Key::Tab => "\t",
        Key::Up => "\x1b[A",
        Key::Down => "\x1b[B",
        Key::Right => "\x1b[C",
        Key::Left => "\x1b[D",
        Key::Home => "\x1b[H",
        Key::End => "\x1b[F",
        Key::Delete => "\x1b[3~",
        Key::Page_Up => "\x1b[5~",
        Key::Page_Down => "\x1b[6~",
        _ => {
            let ch = key.to_unicode()?;
            if state.contains(gdk::ModifierType::CONTROL_MASK) {
                return ch.is_ascii_alphabetic().then(|| vec![ch as u8 & 31]);
            }
            return Some(ch.to_string().into_bytes());
        }
    };
    Some(bytes.as_bytes().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tty_keys() {
        assert_eq!(
            encode(gdk::Key::c, gdk::ModifierType::CONTROL_MASK),
            Some(vec![3])
        );
        assert_eq!(
            encode(gdk::Key::Left, gdk::ModifierType::empty()),
            Some(b"\x1b[D".to_vec())
        );
    }
}
