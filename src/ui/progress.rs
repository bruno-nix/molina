//! progress.rs - the Progress tab: charts of how much you study.
//!
//! 1. Bars for the last 14 days, with a dashed line for your daily goal.
//! 2. Total minutes per source.
//! The bars are drawn by hand with cairo (a small drawing library) so no
//! chart library is needed.

use crate::{hub::Hub, sessions, settings};
use adw::prelude::*;
use gtk4 as gtk;
use libadwaita as adw;
use std::cell::RefCell;
use std::rc::Rc;

/// What the day chart draws.
#[derive(Default, Clone)]
struct DayData {
    days: Vec<(String, i64)>,
    goal: i64,
}

/// Builds the Progress page.
pub fn build(hub: &Rc<Hub>) -> gtk::Widget {
    let data: Rc<RefCell<DayData>> = Rc::new(RefCell::new(DayData::default()));

    // --- Summary line ---
    let summary = gtk::Label::builder().halign(gtk::Align::Start).css_classes(vec!["title-3"]).build();

    // --- Day chart ---
    let chart = gtk::DrawingArea::builder().content_height(220).hexpand(true).build();
    chart.set_draw_func({
        let data = data.clone();
        move |area, cr, width, height| draw_days(area, cr, width, height, &data.borrow())
    });

    // --- Per-source list ---
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(vec!["boxed-list"])
        .build();

    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(12)
        .margin_end(12)
        .build();
    page.append(&summary);
    page.append(&heading("Last 14 days (minutes)"));
    page.append(&chart);
    page.append(&heading("Time per source"));
    page.append(&list);

    let clamp = adw::Clamp::builder().maximum_size(640).child(&page).build();
    let scroller = gtk::ScrolledWindow::builder().child(&clamp).build();

    let redraw = {
        let (hub, data, summary, chart, list) = (hub.clone(), data.clone(), summary.clone(), chart.clone(), list.clone());
        move || refresh(&hub, &data, &summary, &chart, &list)
    };
    redraw();
    hub.listen(redraw);

    scroller.upcast()
}

/// A small section title.
fn heading(text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).halign(gtk::Align::Start).css_classes(vec!["heading"]).build()
}

/// Reloads the numbers and redraws.
fn refresh(hub: &Rc<Hub>, data: &Rc<RefCell<DayData>>, summary: &gtk::Label, chart: &gtk::DrawingArea, list: &gtk::ListBox) {
    let days = sessions::minutes_per_day(&hub.conn, 14).unwrap_or_default();
    let goal = settings::goal_minutes(&hub.conn);

    let week: i64 = days.iter().rev().take(7).map(|(_, m)| m).sum();
    let streak = sessions::current_streak(&hub.conn).unwrap_or(0);
    summary.set_label(&format!("{week} min this week · {streak} day streak · goal {goal} min/day"));

    *data.borrow_mut() = DayData { days, goal };
    chart.queue_draw();

    // Per-source rows with a level bar.
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    let per_source = sessions::minutes_per_source(&hub.conn).unwrap_or_default();
    let max = per_source.iter().map(|(_, m)| *m).max().unwrap_or(0).max(1);
    for (title, minutes) in &per_source {
        let bar = gtk::LevelBar::builder()
            .min_value(0.0)
            .max_value(max as f64)
            .value(*minutes as f64)
            .width_request(160)
            .valign(gtk::Align::Center)
            .build();
        let row = adw::ActionRow::builder()
            .title(gtk::glib::markup_escape_text(title))
            .subtitle(format!("{minutes} min"))
            .build();
        row.add_suffix(&bar);
        list.append(&row);
    }
    if per_source.is_empty() {
        list.append(&adw::ActionRow::builder().title("No sources yet").subtitle("Add one in the Library.").build());
    }
}

/// Draws the day bars. `cr` is the cairo "pen".
fn draw_days(area: &gtk::DrawingArea, cr: &gtk::cairo::Context, width: i32, height: i32, data: &DayData) {
    if data.days.is_empty() {
        return;
    }
    let (w, h) = (width as f64, height as f64);
    let text = area.color(); // the theme's text colour, so it works in dark mode
    let (left, bottom, top) = (8.0, 22.0, 14.0);
    let chart_h = h - bottom - top;

    // Scale so the tallest bar (or the goal) fills the chart.
    let max = data.days.iter().map(|(_, m)| *m).max().unwrap_or(0).max(data.goal).max(1) as f64;
    let slot = (w - left * 2.0) / data.days.len() as f64;

    // Bars.
    cr.set_source_rgb(0.21, 0.52, 0.89);
    for (i, (_, minutes)) in data.days.iter().enumerate() {
        let bar_h = (*minutes as f64 / max) * chart_h;
        let x = left + i as f64 * slot + slot * 0.2;
        cr.rectangle(x, top + chart_h - bar_h, slot * 0.6, bar_h.max(if *minutes > 0 { 2.0 } else { 0.0 }));
        let _ = cr.fill();
    }

    // Dashed goal line.
    let goal_y = top + chart_h - (data.goal as f64 / max) * chart_h;
    cr.set_source_rgba(text.red() as f64, text.green() as f64, text.blue() as f64, 0.5);
    cr.set_line_width(1.0);
    cr.set_dash(&[5.0, 4.0], 0.0);
    cr.move_to(left, goal_y);
    cr.line_to(w - left, goal_y);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);

    // Day numbers under the bars (the last two characters of the date).
    cr.set_source_rgba(text.red() as f64, text.green() as f64, text.blue() as f64, 0.7);
    cr.set_font_size(11.0);
    for (i, (day, _)) in data.days.iter().enumerate() {
        let label = day.get(8..).unwrap_or("");
        cr.move_to(left + i as f64 * slot + slot * 0.25, h - 6.0);
        let _ = cr.show_text(label);
    }
}
