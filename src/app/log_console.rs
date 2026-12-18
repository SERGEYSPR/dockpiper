use super::log_export::LogExport;
use crate::domain::{BoundedLogBuffer, LogChannel, LogRecord};
use relm4::{gtk, gtk::prelude::*};
use std::{
    cell::Cell,
    collections::VecDeque,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
};

// The Engine replays history when switching Follow. Only reselect content
// when the same range, including its initial timestamp, survived that replay.
struct Selection {
    start: i32,
    end: i32,
    checksum: u64,
}

impl Selection {
    fn capture(buffer: &gtk::TextBuffer) -> Option<Self> {
        let (start, end) = buffer.selection_bounds()?;
        Some(Self {
            start: start.offset(),
            end: end.offset(),
            checksum: Self::checksum(buffer, start, &end),
        })
    }

    fn checksum(buffer: &gtk::TextBuffer, mut start: gtk::TextIter, end: &gtk::TextIter) -> u64 {
        start.set_line_offset(0);
        let mut hash = DefaultHasher::new();
        buffer.text(&start, end, true).hash(&mut hash);
        hash.finish()
    }

    fn restore(&self, buffer: &gtk::TextBuffer) -> bool {
        if buffer.has_selection() {
            return true;
        }
        if buffer.char_count() < self.end {
            return false;
        }
        let start = buffer.iter_at_offset(self.start);
        let end = buffer.iter_at_offset(self.end);
        if Self::checksum(buffer, start, &end) == self.checksum {
            buffer.select_range(&end, &start);
        }
        true
    }
}

struct Row {
    chars: i32,
    visible: bool,
}

pub(super) struct LogConsole {
    pub root: gtk::Box,
    pub toolbar: gtk::Box,
    pub search: gtk::SearchEntry,
    pub follow: gtk::Switch,
    pub clear: gtk::Button,
    footer: gtk::Label,
    pub export: LogExport,
    scroll: gtk::ScrolledWindow,
    view: gtk::TextView,
    anchor: Option<(chrono::DateTime<chrono::FixedOffset>, i32)>,
    buffer: gtk::TextBuffer,
    time: gtk::TextTag,
    source: [gtk::TextTag; 4],
    stdout: gtk::TextTag,
    stderr: gtk::TextTag,
    hidden: gtk::TextTag,
    generation: Option<u64>,
    query: String,
    rows: VecDeque<Row>,
    evicted: u64,
    visible: usize,
    replay: Rc<Cell<f64>>,
    selection: Option<Selection>,
    tail: Rc<Cell<bool>>,
}

fn log_color(buffer: &gtk::TextBuffer, value: &str) -> gtk::TextTag {
    // Text tags override the stylesheet, including the high-contrast palette.
    let tag = buffer
        .create_tag(None, &[("foreground", &value)])
        .expect("anonymous tag");
    relm4::adw::StyleManager::default()
        .bind_property("high-contrast", &tag, "foreground-set")
        .invert_boolean()
        .sync_create()
        .build();
    tag
}

pub(super) fn output_view(name: &str) -> gtk::TextView {
    let view = gtk::TextView::builder()
        .editable(false)
        .monospace(true)
        .pixels_above_lines(2)
        .pixels_below_lines(2)
        .build();
    view.update_property(&[gtk::accessible::Property::Label(name)]);
    view
}

impl LogConsole {
    pub fn new() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 16);
        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Search logs"));
        search.update_property(&[gtk::accessible::Property::Label("Search logs")]);
        search.set_hexpand(true);
        search.add_css_class("page-search");
        let follow = gtk::Switch::new();
        follow.add_css_class("log-follow");
        follow.set_valign(gtk::Align::Center);
        follow.set_tooltip_text(Some("Follow live output while running"));
        let label = gtk::Label::with_mnemonic("_Follow");
        label.set_mnemonic_widget(Some(&follow));
        let clear = gtk::Button::with_label("Clear");
        clear.add_css_class("page-refresh");
        clear.set_tooltip_text(Some("Clear retained output from this view"));
        toolbar.append(&search);
        toolbar.append(&follow);
        toolbar.append(&label);
        toolbar.append(&clear);
        root.append(&toolbar);

        let panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
        panel.add_css_class("log-console");
        let view = output_view("Log output");
        let buffer = view.buffer();
        let color = |value| log_color(&buffer, value);
        let time = color("#bcc9df");
        let source = ["#dcb1ff", "#84d9ff", "#8cf1ba", "#ffe29a"].map(color);
        let stdout = color("#77dfbf");
        let stderr = color("#ffad94");
        let hidden = buffer
            .create_tag(None, &[("invisible", &true)])
            .expect("anonymous tag");
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_vexpand(true);
        scroll.set_child(Some(&view));
        panel.append(&scroll);
        let footer = gtk::Label::new(None);
        footer.set_xalign(0.);
        footer.set_wrap(true);
        footer.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        footer.set_hexpand(true);
        actions.append(&footer);
        let export = LogExport::new(&buffer, &footer, &search);
        actions.append(&export.button);
        panel.append(&actions);
        root.append(&panel);

        let replay = Rc::new(Cell::new(0.0));
        let tail = Rc::new(Cell::new(false));
        let saved = replay.clone();
        let pinned = tail.clone();
        let text = buffer.clone();
        scroll.vadjustment().connect_changed(move |adj| {
            if saved.get() > 0. {
                adj.set_value(saved.get());
                if adj.value() >= saved.get() {
                    saved.set(0.);
                }
            } else if pinned.get() && !text.has_selection() {
                adj.set_value(adj.upper() - adj.page_size());
            }
        });
        let pinned = tail.clone();
        scroll.vadjustment().connect_value_changed(move |adj| {
            pinned.set(at_bottom(adj));
        });
        Self {
            root,
            toolbar,
            search,
            follow,
            clear,
            footer,
            export,
            scroll,
            view,
            anchor: None,
            buffer,
            time,
            source,
            stdout,
            stderr,
            hidden,
            generation: None,
            query: String::new(),
            rows: VecDeque::new(),
            evicted: 0,
            visible: 0,
            replay,
            selection: None,
            tail,
        }
    }

    pub fn reset(&mut self) {
        self.clear_rows();
        self.generation = None;
        self.anchor = None;
        self.selection = None;
        self.search.set_text("");
        self.replay.set(0.);
        self.scroll.hadjustment().set_value(0.);
        self.scroll.vadjustment().set_value(0.);
    }

    pub(super) fn clear_rows(&mut self) {
        self.export.button.set_sensitive(false);
        self.rows.clear();
        self.visible = 0;
        self.evicted = 0;
        self.buffer.set_text("");
    }

    // A service change replays a different number of rows. Return to the
    // first surviving instant rather than the old pixel offset in that case.
    pub(super) fn remember_time(&mut self) {
        if at_bottom(&self.scroll.vadjustment()) || self.rows.is_empty() {
            return;
        }
        let (start, _) = self.view.line_at_y(self.view.visible_rect().y());
        let mut end = start;
        end.forward_to_tag_toggle(Some(&self.time));
        let header = self.buffer.text(&start, &end, true);
        let stamp = header.trim_end_matches([' ', '│']);
        self.anchor = chrono::DateTime::parse_from_rfc3339(stamp)
            .ok()
            .map(|time| (time, self.view.line_yrange(&start).1));
    }

    fn restore_time(&mut self, logs: &BoundedLogBuffer) {
        let Some((anchor, height)) = self.anchor else {
            return;
        };
        let mut y = 0;
        for (row, record) in self.rows.iter().zip(logs.records()) {
            if row.visible
                && record.timestamp.as_ref().is_some_and(|t| {
                    chrono::DateTime::parse_from_rfc3339(t).is_ok_and(|time| time >= anchor)
                })
            {
                self.tail.set(false);
                self.replay.set(f64::from(y));
                self.anchor = None;
                return;
            }
            if row.visible {
                y += height;
            }
        }
        if self.visible > 0 {
            self.anchor = None;
        }
    }

    // One entry per retained record, including hidden ones. GTK maintains the
    // selection and first visible paragraph when the oldest prefix is deleted.
    pub fn render<'a>(
        &mut self,
        logs: &BoundedLogBuffer,
        generation: u64,
        query: &str,
        source: impl Fn(usize) -> Option<&'a str>,
    ) {
        let adj = self.scroll.vadjustment();
        if self.generation != Some(generation) {
            self.selection = Selection::capture(&self.buffer);
            self.replay
                .set(if at_bottom(&adj) && self.selection.is_none() {
                    0.
                } else {
                    adj.value()
                });
            self.clear_rows();
            self.generation = Some(generation);
        } else if logs.records().is_empty() && !self.rows.is_empty() {
            self.replay.set(0.);
            self.selection = None;
            self.clear_rows();
        }
        self.tail
            .set(self.follow.is_active() && at_bottom(&adj) && !self.buffer.has_selection());
        let dropped = usize::try_from(logs.evicted_count().saturating_sub(self.evicted))
            .unwrap_or(usize::MAX);
        let mut removed = 0;
        for row in self.rows.drain(..dropped.min(self.rows.len())) {
            removed += row.chars;
            self.visible -= usize::from(row.visible);
        }
        if removed > 0 {
            self.buffer.delete(
                &mut self.buffer.start_iter(),
                &mut self.buffer.iter_at_offset(removed),
            );
        }
        self.evicted = logs.evicted_count();
        let query = query.trim().to_lowercase();
        let changed = self.query != query;
        self.query = query;
        let start = if changed { 0 } else { self.rows.len() };
        let mut offset = if changed { 0 } else { self.buffer.char_count() };
        // GtkTextBuffer's insert mark has right gravity. Keep a selection that
        // ends exactly at the tail from growing to include each new record.
        let selection = self.buffer.selection_bounds().and_then(|(_, end)| {
            end.is_end().then(|| {
                (
                    self.buffer.cursor_position(),
                    self.buffer
                        .iter_at_mark(&self.buffer.selection_bound())
                        .offset(),
                )
            })
        });
        for (index, record) in logs.records().iter().enumerate().skip(start) {
            let visible = self.query.is_empty() || record.text.to_lowercase().contains(&self.query);
            if index == self.rows.len() {
                self.append(record, source(index));
                self.rows.push_back(Row {
                    chars: self.buffer.char_count() - offset,
                    visible: true,
                });
                self.visible += 1;
            }
            let row = &mut self.rows[index];
            if row.visible != visible {
                let from = self.buffer.iter_at_offset(offset);
                let to = self.buffer.iter_at_offset(offset + row.chars);
                if visible {
                    self.buffer.remove_tag(&self.hidden, &from, &to);
                    self.visible += 1;
                } else {
                    self.buffer.apply_tag(&self.hidden, &from, &to);
                    self.visible -= 1;
                }
                row.visible = visible;
            }
            offset += row.chars;
        }
        self.restore_time(logs);
        if self
            .selection
            .as_ref()
            .is_some_and(|saved| saved.restore(&self.buffer))
        {
            self.selection = None;
        }
        if let Some((cursor, bound)) = selection {
            self.buffer.select_range(
                &self.buffer.iter_at_offset(cursor),
                &self.buffer.iter_at_offset(bound),
            );
        }
    }

    fn append(&self, record: &LogRecord, source: Option<&str>) {
        let mut end = self.buffer.end_iter();
        let stamp = record
            .timestamp
            .as_deref()
            .unwrap_or("Time unavailable")
            .replace('\0', "�");
        self.buffer
            .insert_with_tags(&mut end, &format!("{stamp:<30} │ "), &[&self.time]);
        if let Some(name) = source {
            let service = name.split_once(" / ").map_or(name, |(s, _)| s);
            let color = service.bytes().fold(0usize, |n, b| {
                n.wrapping_mul(31).wrapping_add(usize::from(b))
            }) % self.source.len();
            let name = name.replace(['\0', '\n', '\r'], "�");
            self.buffer.insert_with_tags(
                &mut end,
                &format!("{name:<12} │ "),
                &[&self.source[color]],
            );
        }
        let (channel, tag) = match record.channel {
            LogChannel::Stdout => ("stdout", &self.stdout),
            LogChannel::Stderr => ("stderr", &self.stderr),
            LogChannel::Combined => ("combined", &self.stdout),
        };
        self.buffer
            .insert_with_tags(&mut end, &format!("{channel:<8} │ "), &[tag]);
        let text = record
            .text
            .trim_end_matches(['\n', '\r'])
            .replace('\0', "�");
        self.buffer.insert(&mut end, &format!("{text}\n"));
    }

    pub fn status(&self, state: &str, incomplete: bool, logs: &BoundedLogBuffer) {
        use std::fmt::Write;
        let mut text = format!("●  {state}  ·  ");
        if !self.query.is_empty() {
            let _ = write!(text, "{} of ", self.visible);
        }
        let _ = write!(text, "{} records", logs.records().len());
        if logs.evicted_count() > 0 {
            let _ = write!(text, "  ·  {} oldest discarded", logs.evicted_count());
        }
        if logs.truncated_count() > 0 {
            let _ = write!(text, "  ·  {} truncated", logs.truncated_count());
        }
        self.footer.set_label(&text);
        if incomplete || logs.truncated_count() > 0 || logs.evicted_count() > 0 {
            self.footer.add_css_class("incomplete");
        } else {
            self.footer.remove_css_class("incomplete");
        }
        self.clear.set_sensitive(!logs.records().is_empty());
        self.export.button.set_sensitive(
            self.visible > 0 && self.query == self.search.text().trim().to_lowercase(),
        );
    }
}

fn at_bottom(adj: &gtk::Adjustment) -> bool {
    adj.value() + adj.page_size() >= adj.upper() - 2.
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::log_export::visible_text;
    #[gtk::test]
    #[ignore = "requires a display (run with xvfb-run)"]
    fn export_freezes_only_visible_retained_records() {
        use relm4::adw;
        adw::init().unwrap();
        let mut console = LogConsole::new();
        let mut logs = BoundedLogBuffer::new(3, 64);
        let row = |channel, text: &str| LogRecord {
            channel,
            timestamp: None,
            text: text.into(),
        };
        logs.push(row(LogChannel::Combined, "yes evicted"));
        logs.push(row(LogChannel::Stdout, "YES first"));
        console.search.set_text("yes");
        console.render(&logs, 1, "yes", |_| Some("api / one"));
        logs.push(row(LogChannel::Combined, "hidden"));
        logs.push(row(LogChannel::Stderr, "yes second"));
        console.render(&logs, 1, "yes", |_| Some("api / two"));
        console.status("Live", false, &logs);
        assert!(
            console
                .footer
                .label()
                .contains("2 of 3 records  ·  1 oldest discarded")
        );
        let frozen = visible_text(&console.buffer);
        logs.push(row(LogChannel::Combined, &"yes".repeat(25)));
        console.render(&logs, 1, "yes", |_| Some("api / two"));
        console.status("Live", false, &logs);
        assert!(console.footer.label().contains("1 truncated"));
        assert!(!format!("{logs:?}").contains("yes"));
        assert_eq!(
            frozen,
            "Time unavailable               │ api / one    │ stdout   │ YES first\nTime unavailable               │ api / two    │ stderr   │ yes second\n"
        );
    }
}
