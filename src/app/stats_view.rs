use super::InspectionState;
use crate::domain::{ContainerStatsView, StatsHistory};
use relm4::gtk::{self, cairo, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

pub(super) struct StatsView {
    pub(super) root: gtk::ScrolledWindow,
    status: gtk::Label,
    history: Rc<RefCell<Arc<StatsHistory>>>,
    cards: Rc<Vec<Card>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Metric {
    Cpu,
    Memory,
    Network,
    Block,
}

impl Metric {
    fn title(self) -> &'static str {
        match self {
            Self::Cpu => "CPU usage",
            Self::Memory => "Memory usage",
            Self::Network => "Network I/O",
            Self::Block => "Block I/O",
        }
    }

    fn series(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Cpu => &[("", "wr_primary")],
            Self::Memory => &[("", "wr_cube")],
            Self::Network => &[("RX", "wr_rx"), ("TX", "wr_primary")],
            Self::Block => &[("Read", "wr_read"), ("Write", "wr_cube")],
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn values(self, point: &ContainerStatsView) -> [Option<f64>; 2] {
        match self {
            Self::Cpu => [point.cpu_percent, None],
            Self::Memory => [point.memory_usage.map(|v| v as f64), None],
            Self::Network => [point.rx_per_second, point.tx_per_second],
            Self::Block => [point.read_per_second, point.write_per_second],
        }
    }

    fn format(self, mut value: f64) -> String {
        if self == Self::Cpu {
            return format!("{}%", decimal(value));
        }
        let mut unit = "B";
        for larger in ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
            if value < 1024.0 || (unit == "B" && value < 2048.0) {
                break;
            }
            unit = larger;
            value /= 1024.0;
        }
        let rate = if self == Self::Memory { "" } else { "/s" };
        format!("{} {unit}{rate}", decimal(value))
    }
}

#[allow(clippy::cast_precision_loss)]
pub(super) fn row_usage(point: &ContainerStatsView) -> String {
    let cpu = point
        .cpu_percent
        .map_or_else(|| "—".into(), |v| Metric::Cpu.format(v));
    let memory = point
        .memory_usage
        .map_or_else(|| "—".into(), |v| Metric::Memory.format(v as f64));
    format!("{cpu} · {memory}")
}

fn decimal(value: f64) -> String {
    if value > 0.0 && value < 0.01 {
        return "<0.01".into();
    }
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').into()
}

struct Card {
    metric: Metric,
    labels: Vec<gtk::Label>,
    plot: gtk::DrawingArea,
}

impl StatsView {
    pub(super) fn new() -> Self {
        let root = gtk::ScrolledWindow::new();
        root.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
        root.set_child(Some(&content));
        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let status = gtk::Label::new(None);
        status.set_hexpand(true);
        status.set_wrap(true);
        status.set_xalign(0.0);
        status.add_css_class("dim-label");
        toolbar.append(&status);
        let range = gtk::DropDown::from_strings(&["Last minute", "Last 5 minutes"]);
        range.set_selected(1);
        range.add_css_class("metric-range");
        range.update_property(&[gtk::accessible::Property::Label("Statistics time range")]);
        toolbar.append(&range);
        content.append(&toolbar);
        let grid = gtk::FlowBox::new();
        grid.add_css_class("metric-grid");
        grid.set_selection_mode(gtk::SelectionMode::None);
        grid.set_homogeneous(true);
        grid.set_min_children_per_line(1);
        grid.set_max_children_per_line(2);
        grid.set_column_spacing(12);
        grid.set_row_spacing(12);
        grid.set_vexpand(true);
        content.append(&grid);

        let history = Rc::new(RefCell::new(Arc::<StatsHistory>::default()));
        let span = Rc::new(Cell::new(300));
        let mut cards = Vec::new();
        for metric in [Metric::Cpu, Metric::Memory, Metric::Network, Metric::Block] {
            let card = gtk::Box::new(gtk::Orientation::Vertical, 4);
            card.set_width_request(380);
            card.add_css_class("metric-card");
            let title = gtk::Label::new(Some(metric.title()));
            title.add_css_class("metric-heading");
            title.set_xalign(0.0);
            card.append(&title);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let mut labels = Vec::new();
            for &(name, token) in metric.series() {
                let label = gtk::Label::new(None);
                label.set_selectable(true);
                if name.is_empty() {
                    label.add_css_class("metric-primary");
                } else {
                    let dot = gtk::DrawingArea::new();
                    dot.set_content_width(12);
                    dot.set_draw_func(move |area, cr, _, h| {
                        cr.set_source_color(&color(area, token));
                        cr.arc(6., f64::from(h) / 2., 5., 0., std::f64::consts::TAU);
                        let _ = cr.fill();
                    });
                    row.append(&dot);
                    label.set_margin_end(12);
                }
                row.append(&label);
                labels.push(label);
            }
            card.append(&row);
            let plot = gtk::DrawingArea::new();
            plot.set_vexpand(true);
            plot.set_content_height(120);
            plot.set_accessible_role(gtk::AccessibleRole::Presentation);
            let data = history.clone();
            let window = span.clone();
            plot.set_draw_func(move |area, cr, w, h| {
                let chart = Chart::new(metric, &data.borrow(), window.get());
                let _ = chart.draw(area, cr, f64::from(w), f64::from(h));
            });
            card.append(&plot);
            grid.insert(&card, -1);
            cards.push(Card {
                metric,
                labels,
                plot,
            });
        }
        let cards = Rc::new(cards);
        let targets = cards.clone();
        range.connect_selected_notify(move |range| {
            span.set(if range.selected() == 0 { 60 } else { 300 });
            for card in &*targets {
                card.plot.queue_draw();
            }
        });
        Self {
            root,
            status,
            history,
            cards,
        }
    }

    pub(super) fn update(&self, inspection: &InspectionState, connected: bool) {
        let history = &inspection.stats;
        let latest = history.points().back();
        let status = if !inspection.running {
            "Statistics require a running container."
        } else if !connected || inspection.stats_ended {
            "Statistics stream ended. Values are no longer live."
        } else if latest.is_none() {
            "Waiting for statistics…"
        } else {
            ""
        };
        if self.status.text() != status {
            self.status.set_label(status);
        }
        if Arc::ptr_eq(&self.history.borrow(), history) {
            return;
        }
        self.history.replace(history.clone());
        for card in &*self.cards {
            let metric = card.metric;
            let values = latest.map_or([None; 2], |p| metric.values(p));
            for ((label, (name, _)), value) in card.labels.iter().zip(metric.series()).zip(values) {
                let value = value.map_or_else(|| "unavailable".into(), |v| metric.format(v));
                let text = if name.is_empty() {
                    value
                } else {
                    format!("{name} {value}")
                };
                if label.text() != text {
                    label.set_label(&text);
                    label.update_property(&[gtk::accessible::Property::Label(&format!(
                        "{} {text}",
                        metric.title()
                    ))]);
                }
            }
            card.plot.queue_draw();
        }
    }
}

#[expect(
    deprecated,
    reason = "GTK 4.10 still needs StyleContext to resolve named CSS colors for Cairo"
)]
fn color(area: &gtk::DrawingArea, token: &str) -> gtk::gdk::RGBA {
    let context = area.style_context();
    context.lookup_color(token).unwrap_or_else(|| area.color())
}

type Segment = Vec<(f64, f64)>;

struct Chart {
    metric: Metric,
    end: Duration,
    seconds: u64,
    ceiling: f64,
    lines: [Vec<Segment>; 2],
}

impl Chart {
    fn new(metric: Metric, history: &StatsHistory, seconds: u64) -> Self {
        let end = history.points().back().map_or(Duration::ZERO, |p| p.at);
        let mut lines: [Vec<Segment>; 2] = [vec![], vec![]];
        let mut previous = None;
        let mut peak = 0.0_f64;
        let mut connected = [false; 2];
        let window = Duration::from_secs(seconds);
        for point in history.points() {
            let age = end.saturating_sub(point.at);
            if age > window || point.at.is_zero() {
                continue;
            }
            // Docker normally samples every second. Do not span outages,
            // repeated timestamps or a missing counter with an invented line.
            if previous
                .and_then(|last| point.at.checked_sub(last))
                .is_none_or(|gap| gap.is_zero() || gap > Duration::from_secs(3))
            {
                connected = [false; 2];
            }
            previous = Some(point.at);
            let x = 1.0 - age.as_secs_f64() / window.as_secs_f64();
            for (i, value) in metric.values(point).into_iter().enumerate() {
                if let Some(y) = value {
                    peak = peak.max(y);
                    if !connected[i] {
                        lines[i].push(Vec::new());
                    }
                    lines[i].last_mut().unwrap().push((x, y));
                }
                connected[i] = value.is_some();
            }
        }
        let ceiling = if metric == Metric::Cpu {
            (peak / 10.).ceil().max(1.) * 10.
        } else {
            2.0_f64.powf(peak.max(4.).log2().ceil())
        };
        Self {
            metric,
            end,
            seconds,
            ceiling,
            lines,
        }
    }

    fn draw(
        &self,
        area: &gtk::DrawingArea,
        cr: &cairo::Context,
        w: f64,
        h: f64,
    ) -> Result<(), cairo::Error> {
        if self.end.is_zero() {
            return Ok(());
        }
        let (left, top, right, bottom) = (94., 12., w - 12., h - 26.);
        let width = right - left;
        let height = bottom - top;
        cr.set_font_size(12.);
        cr.set_line_width(1.);
        let grid = color(area, "wr_border");
        let text = color(area, "wr_secondary");
        for i in 0..=4 {
            let fraction = f64::from(i) / 4.;
            let y = bottom - height * fraction;
            let tick = self.metric.format(self.ceiling * fraction);
            cr.set_source_color(&text);
            cr.move_to(left - 9. - cr.text_extents(&tick)?.width(), y + 4.);
            cr.show_text(&tick)?;
            cr.set_source_color(&grid);
            cr.move_to(left, y);
            cr.line_to(right, y);
            cr.stroke()?;
        }
        let count: u32 = if width >= 360. { 5 } else { 3 };
        for i in 0..=count {
            let x = left + width * f64::from(i) / f64::from(count);
            let age = self.seconds * u64::from(count - i) / u64::from(count);
            if let Some(at) = self
                .end
                .as_secs()
                .checked_sub(age)
                .and_then(|s| i64::try_from(s).ok())
                .and_then(|s| gtk::glib::DateTime::from_unix_local(s).ok())
            {
                let tick = format!("{:02}:{:02}:{:02}", at.hour(), at.minute(), at.second());
                let size = cr.text_extents(&tick)?.width();
                cr.set_source_color(&text);
                cr.move_to((x - size / 2.).min(w - size - 1.), h - 5.);
                cr.show_text(&tick)?;
            }
            cr.set_source_color(&grid);
            cr.move_to(x, top);
            cr.line_to(x, bottom);
            cr.stroke()?;
        }
        cr.set_line_width(1.8);
        cr.set_line_join(cairo::LineJoin::Round);
        for (i, (_, token)) in self.metric.series().iter().enumerate() {
            let ink = color(area, token);
            let fill = cairo::LinearGradient::new(0., top, 0., bottom);
            for (offset, opacity) in [(0., 0.28), (1., 0.025)] {
                fill.add_color_stop_rgba(
                    offset,
                    ink.red().into(),
                    ink.green().into(),
                    ink.blue().into(),
                    opacity,
                );
            }
            if i == 1 {
                cr.set_dash(&[6., 3.], 0.);
            }
            for segment in &self.lines[i] {
                cr.set_source_color(&ink);
                for &(x, y) in segment {
                    cr.line_to(left + width * x, bottom - height * y / self.ceiling);
                }
                if segment.len() == 1 {
                    let (x, y) = cr.current_point()?;
                    cr.arc(x, y, 2.4, 0., std::f64::consts::TAU);
                    cr.fill()?;
                } else {
                    cr.stroke_preserve()?;
                    cr.line_to(cr.current_point()?.0, bottom);
                    cr.line_to(left + width * segment[0].0, bottom);
                    cr.set_source(&fill)?;
                    cr.fill()?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ContainerStatsSample;

    fn sample(at: u64, counter: u64) -> ContainerStatsSample {
        ContainerStatsSample {
            read_at: Some(Duration::from_secs(at)),
            network_rx: Some(counter),
            network_tx: Some(at),
            memory_usage: Some(146 * 1024 * 1024),
            cpu_total: Some(at * 50),
            system_cpu: Some(at * 100),
            online_cpus: Some(4),
            ..Default::default()
        }
    }

    #[test]
    fn rates_and_spikes_use_the_selected_window_and_keep_gaps() {
        let mut history = StatsHistory::default();
        for (at, rx) in [(100, 0), (102, 2048), (103, 1), (104, 100), (170, 200)] {
            history.push(sample(at, rx));
        }
        let all = Chart::new(Metric::Network, &history, 300);
        assert_eq!(all.lines[0].len(), 3);
        assert_eq!(all.lines[1].len(), 2);
        assert_eq!(Metric::Network.format(all.lines[0][0][0].1), "1024 B/s");
        assert!(all.ceiling >= 1024.);
        let last = Chart::new(Metric::Network, &history, 60);
        assert_eq!(last.lines[0], [vec![(1., 100. / 66.)]]);
        assert!(last.ceiling < all.ceiling);
        let cpu = Chart::new(Metric::Cpu, &history, 300);
        assert!(cpu.ceiling >= 200.);
        assert_eq!(Metric::Cpu.format(cpu.lines[0][0][0].1), "200%");
    }

    #[test]
    fn repeated_and_out_of_order_samples_start_new_segments() {
        let mut history = StatsHistory::default();
        for at in [100, 103, 103, 99, 104] {
            history.push(sample(at, 0));
        }
        let chart = Chart::new(Metric::Memory, &history, 60);
        let lengths: Vec<_> = chart.lines[0].iter().map(Vec::len).collect();
        assert_eq!(lengths, [2, 1, 2]);
    }

    #[test]
    fn first_sample_only_supplies_observed_memory_at_right_edge() {
        let mut history = StatsHistory::default();
        history.push(sample(1200, 4096));
        let memory = Chart::new(Metric::Memory, &history, 300);
        assert_eq!(memory.lines[0], [vec![(1., 146. * 1024. * 1024.)]]);
        assert_eq!(Metric::Memory.format(memory.lines[0][0][0].1), "146 MiB");
        for metric in [Metric::Cpu, Metric::Network, Metric::Block] {
            let chart = Chart::new(metric, &history, 300);
            assert!(chart.lines.iter().all(Vec::is_empty));
        }
    }
}
