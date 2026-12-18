use super::{App, AppMsg, image_view::format_size};
use crate::domain::UsageState;
use relm4::{ComponentSender, gtk, gtk::prelude::*};

pub(super) struct UsageCard {
    bar: gtk::DrawingArea,
    total: gtk::Label,
    values: [gtk::Label; 3],
}

const COLORS: [&str; 3] = ["#145bff", "#ab98ff", "#77c9ff"];

impl UsageCard {
    pub(super) fn new(parent: &gtk::Box, sender: &ComponentSender<App>) -> Self {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("image-details-card");
        let title = gtk::Label::new(Some("Disk usage"));
        title.set_xalign(0.);
        title.add_css_class("title-2");
        card.append(&title);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        line.set_margin_top(16);
        line.set_margin_bottom(10);
        let bar = gtk::DrawingArea::new();
        bar.set_hexpand(true);
        bar.set_valign(gtk::Align::Center);
        bar.set_content_height(18);
        bar.add_css_class("usage-bar");
        bar.set_overflow(gtk::Overflow::Hidden);
        line.append(&bar);
        let total = gtk::Label::new(None);
        line.append(&total);
        card.append(&line);
        let values = std::array::from_fn(|i| {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            row.add_css_class("usage-line");
            let swatch = gtk::Label::new(None);
            swatch.set_markup(&format!("<span foreground='{}'>■</span>", COLORS[i]));
            row.append(&swatch);
            let name = gtk::Label::new(Some(["Images", "Volumes", "Build cache"][i]));
            name.set_xalign(0.);
            name.set_hexpand(true);
            row.append(&name);
            let value = gtk::Label::new(None);
            row.append(&value);
            if i == 2 {
                row.set_tooltip_text(Some("Excludes cache shared with images."));
            }
            card.append(&row);
            value
        });
        let review = gtk::MenuButton::builder()
            .label("Review cleanup")
            .halign(gtk::Align::Start)
            .margin_top(12)
            .build();
        review.add_css_class("usage-review");
        let menu = gtk::Popover::new();
        let options = gtk::Box::new(gtk::Orientation::Vertical, 4);
        for (text, images) in [("Unused images", true), ("Unattached volumes", false)] {
            let button = gtk::Button::with_label(text);
            button.add_css_class("flat");
            let popup = menu.downgrade();
            let input = sender.input_sender().clone();
            button.connect_clicked(move |_| {
                if let Some(menu) = popup.upgrade() {
                    menu.popdown();
                }
                let _ = input.send(if images {
                    AppMsg::ReviewImages
                } else {
                    AppMsg::ReviewVolumes
                });
            });
            options.append(&button);
        }
        menu.set_child(Some(&options));
        review.set_popover(Some(&menu));
        card.append(&review);
        parent.append(&card);
        Self { bar, total, values }
    }

    #[allow(clippy::cast_precision_loss)]
    pub(super) fn update(&self, state: &UsageState) {
        let mut shares = [0.; 3];
        let (values, total, status) = match state {
            UsageState::Measured(data) => (
                [data.images, data.volumes, data.exclusive_cache],
                data.total(),
                "Incomplete measurements",
            ),
            UsageState::Loading => ([None; 3], None, "Measuring…"),
            UsageState::Stale => ([None; 3], None, "Stale · Refresh to measure again"),
            _ => ([None; 3], None, "Measurements unavailable"),
        };
        let draw = total.is_some_and(|n| n > 0);
        self.bar.set_visible(draw);
        self.total.set_label(&total.map_or_else(
            || status.to_owned(),
            |_| format!("{} measured", format_size(total)),
        ));
        for (i, size) in values.into_iter().enumerate() {
            let mut text = format_size(size);
            if let (Some(size), Some(total)) = (size, total.filter(|n| *n > 0)) {
                shares[i] = size as f64 / total as f64;
                text = format!("{text} ({:.0}%)", shares[i] * 100.);
            }
            self.values[i].set_label(&text);
        }
        self.bar.set_draw_func(move |_, cr, w, h| {
            let mut x = 0.;
            for (color, share) in COLORS.into_iter().zip(shares) {
                let color = gtk::gdk::RGBA::parse(color).expect("usage palette");
                cr.set_source_rgb(
                    color.red().into(),
                    color.green().into(),
                    color.blue().into(),
                );
                let width = f64::from(w) * share;
                cr.rectangle(x, 0., width, f64::from(h));
                let _ = cr.fill();
                x += width;
            }
        });
    }
}
