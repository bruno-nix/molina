//! dashboard.rs - the home page: cards with your numbers.
//!
//! Layout idea (from the design you shared): a green hero card, a few stat
//! cards, a weekly capsule chart, a goal gauge, what is coming up on your
//! calendar, and a dark "study now" card. The cards sit in a FlowBox, which
//! wraps them automatically, so the page also works on a narrow window.

use super::study;
use crate::{assignments, calendar, dates, hub::Hub, icons, sessions, settings, sources};
use adw::prelude::*;
use gtk4 as gtk;
use gtk::cairo;
use libadwaita as adw;
use std::cell::RefCell;
use std::rc::Rc;

/// Numbers the two drawn charts need.
#[derive(Default, Clone)]
struct ChartData {
    week: Vec<(String, i64)>,
    percent: f64,
}

/// Builds the dashboard page. `goto("calendar")` switches to another page.
pub fn build(hub: &Rc<Hub>, window: &adw::ApplicationWindow, goto: Rc<dyn Fn(&str)>) -> gtk::Widget {
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(false)
        .min_children_per_line(1)
        .max_children_per_line(4)
        .column_spacing(12)
        .row_spacing(12)
        .valign(gtk::Align::Start)
        .build();

    let data: Rc<RefCell<ChartData>> = Rc::new(RefCell::new(ChartData::default()));

    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(14)
        .margin_top(20)
        .margin_bottom(20)
        .margin_start(16)
        .margin_end(16)
        .build();
    let greeting = gtk::Label::builder().halign(gtk::Align::Start).css_classes(vec!["title-1"]).build();
    let sub = gtk::Label::builder().halign(gtk::Align::Start).css_classes(vec!["dim-label"]).build();
    page.append(&greeting);
    page.append(&sub);
    page.append(&flow);

    let clamp = adw::Clamp::builder().maximum_size(1100).child(&page).build();
    let scroller = gtk::ScrolledWindow::builder().child(&clamp).build();

    let redraw = {
        let (hub, window, flow, data, greeting, sub, goto) =
            (hub.clone(), window.clone(), flow.clone(), data.clone(), greeting.clone(), sub.clone(), goto.clone());
        move || fill(&hub, &window, &flow, &data, &greeting, &sub, &goto)
    };
    redraw();
    hub.listen(redraw);
    scroller.upcast()
}

/// A rounded card with a CSS class.
fn card(css: &str, width: i32) -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .css_classes(vec![css.to_string()])
        .width_request(width)
        .build()
}

/// A card title row with an icon on the right.
fn title_row(title: &str, icon: &str, colour: &str) -> gtk::Box {
    let row = gtk::Box::builder().spacing(8).build();
    let label = gtk::Label::builder().label(title).halign(gtk::Align::Start).hexpand(true).css_classes(vec!["card-title"]).build();
    row.append(&label);
    row.append(&icons::image(icon, 18, colour));
    row
}

/// A card showing one big number.
fn stat_card(css: &str, title: &str, number: &str, unit: &str, icon: &str, colour: &str) -> gtk::Box {
    let c = card(css, 200);
    c.append(&title_row(title, icon, colour));
    c.append(&gtk::Label::builder().label(number).halign(gtk::Align::Start).css_classes(vec!["stat-number"]).build());
    c.append(&gtk::Label::builder().label(unit).halign(gtk::Align::Start).wrap(true).css_classes(vec!["stat-unit"]).build());
    c
}

/// Draws a rounded bar ("capsule").
fn pill(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64) {
    let r = w / 2.0;
    cr.new_sub_path();
    cr.arc(x + r, y + r, r, std::f64::consts::PI, 0.0);
    cr.arc(x + r, y + h - r, r, 0.0, std::f64::consts::PI);
    cr.close_path();
}

/// Rebuilds every card from the database.
fn fill(
    hub: &Rc<Hub>,
    window: &adw::ApplicationWindow,
    flow: &gtk::FlowBox,
    data: &Rc<RefCell<ChartData>>,
    greeting: &gtk::Label,
    sub: &gtk::Label,
    goto: &Rc<dyn Fn(&str)>,
) {
    while let Some(child) = flow.first_child() {
        flow.remove(&child);
    }
    let conn = &hub.conn;
    let today = sessions::today(conn).unwrap_or_default();
    let minutes = sessions::minutes_today(conn).unwrap_or(0);
    let goal = settings::goal_minutes(conn).max(1);
    let streak = sessions::current_streak(conn).unwrap_or(0);
    let all = assignments::list(conn).unwrap_or_default();
    let passed = all.iter().filter(|a| a.last_passed == Some(true)).count();
    let failed = all.iter().filter(|a| a.last_passed == Some(false)).count();
    let source_count = sources::list(conn).map(|s| s.len()).unwrap_or(0);

    greeting.set_label("Dashboard");
    sub.set_label(&format!("{} · plan, study and keep your streak going.", dates::pretty_day(&today)));

    *data.borrow_mut() = ChartData {
        week: sessions::minutes_per_day(conn, 7).unwrap_or_default(),
        percent: (minutes as f64 / goal as f64).min(1.0),
    };

    // 1. Hero: studied today.
    let hero = stat_card("hero-card", "Studied today", &minutes.to_string(), &format!("of {goal} min goal"), "clock", "#ffffff");
    let bar = gtk::LevelBar::builder().min_value(0.0).max_value(goal as f64).value(minutes.min(goal) as f64).build();
    hero.append(&bar);
    flow.append(&hero);

    // 2-4. Small stats.
    flow.append(&stat_card("molina-card", "Streak", &streak.to_string(), if streak == 1 { "day in a row" } else { "days in a row" }, "flame", "#2e9e62"));
    flow.append(&stat_card("molina-card", "Projects", &format!("{passed}/{}", passed + failed), "passed reviews", "practice", "#2e9e62"));
    flow.append(&stat_card("molina-card", "Sources", &source_count.to_string(), "books, files and links", "library", "#2e9e62"));

    // 5. Weekly capsule chart.
    let chart_card = card("molina-card", 420);
    chart_card.append(&title_row("This week", "progress", "#2e9e62"));
    let chart = gtk::DrawingArea::builder().content_height(150).hexpand(true).build();
    chart.set_draw_func({
        let data = data.clone();
        move |area, cr, width, height| {
            let d = data.borrow();
            if d.week.is_empty() {
                return;
            }
            let (w, h) = (width as f64, height as f64);
            let text = area.color();
            let max = d.week.iter().map(|(_, m)| *m).max().unwrap_or(0).max(goal).max(1) as f64;
            let slot = w / d.week.len() as f64;
            let bar_w = (slot * 0.5).min(34.0);
            let chart_h = h - 24.0;
            for (i, (day, m)) in d.week.iter().enumerate() {
                let x = i as f64 * slot + (slot - bar_w) / 2.0;
                // Light track.
                cr.set_source_rgba(text.red() as f64, text.green() as f64, text.blue() as f64, 0.08);
                pill(cr, x, 0.0, bar_w, chart_h);
                let _ = cr.fill();
                // Filled part: dark green for today, lighter green for other days.
                let filled = ((*m as f64 / max) * chart_h).max(if *m > 0 { bar_w } else { 0.0 });
                if filled > 0.0 {
                    if i == d.week.len() - 1 {
                        cr.set_source_rgb(0.078, 0.325, 0.176);
                    } else {
                        cr.set_source_rgb(0.18, 0.62, 0.38);
                    }
                    pill(cr, x, chart_h - filled, bar_w, filled);
                    let _ = cr.fill();
                }
                // Weekday letter.
                cr.set_source_rgba(text.red() as f64, text.green() as f64, text.blue() as f64, 0.7);
                cr.set_font_size(12.0);
                let letter = dates::weekday(day).map(|w| &dates::WEEKDAYS[w as usize][..1]).unwrap_or("");
                cr.move_to(x + bar_w / 2.0 - 4.0, h - 4.0);
                let _ = cr.show_text(letter);
            }
        }
    });
    chart_card.append(&chart);
    flow.append(&chart_card);

    // 6. Coming up.
    let upcoming = card("molina-card", 300);
    upcoming.append(&title_row("Coming up", "calendar", "#2e9e62"));
    let events = calendar::upcoming(conn, &today, 4).unwrap_or_default();
    if events.is_empty() {
        upcoming.append(&gtk::Label::builder().label("Nothing planned. Add events or link a calendar.").halign(gtk::Align::Start).wrap(true).css_classes(vec!["dim-label"]).build());
    }
    for e in &events {
        let when = if e.start.is_empty() { dates::pretty_day(&e.day) } else { format!("{} · {}", dates::pretty_day(&e.day), e.start) };
        let item = gtk::Box::builder().orientation(gtk::Orientation::Vertical).margin_top(4).build();
        item.append(&gtk::Label::builder().label(&e.title).halign(gtk::Align::Start).xalign(0.0).wrap(true).css_classes(vec!["heading"]).build());
        item.append(&gtk::Label::builder().label(&when).halign(gtk::Align::Start).css_classes(vec!["dim-label", "caption"]).build());
        upcoming.append(&item);
    }
    let open_cal = gtk::Button::builder().label("Open calendar").halign(gtk::Align::Start).margin_top(6).css_classes(vec!["pill"]).build();
    open_cal.connect_clicked({
        let goto = goto.clone();
        move |_| goto("calendar")
    });
    upcoming.append(&open_cal);
    flow.append(&upcoming);

    // 7. Goal gauge.
    let gauge_card = card("molina-card", 250);
    gauge_card.append(&title_row("Daily goal", "target", "#2e9e62"));
    let gauge = gtk::DrawingArea::builder().content_height(130).hexpand(true).build();
    gauge.set_draw_func({
        let data = data.clone();
        move |area, cr, width, height| {
            let percent = data.borrow().percent;
            let (w, h) = (width as f64, height as f64);
            let text = area.color();
            let radius = (w / 2.0 - 14.0).min(h - 20.0);
            let (cx, cy) = (w / 2.0, h - 14.0);
            cr.set_line_width(18.0);
            cr.set_line_cap(cairo::LineCap::Round);
            cr.set_source_rgba(text.red() as f64, text.green() as f64, text.blue() as f64, 0.1);
            cr.arc(cx, cy, radius, std::f64::consts::PI, 2.0 * std::f64::consts::PI);
            let _ = cr.stroke();
            if percent > 0.0 {
                cr.set_source_rgb(0.12, 0.48, 0.29);
                cr.arc(cx, cy, radius, std::f64::consts::PI, std::f64::consts::PI + percent * std::f64::consts::PI);
                let _ = cr.stroke();
            }
            cr.set_source_rgba(text.red() as f64, text.green() as f64, text.blue() as f64, 1.0);
            cr.set_font_size(26.0);
            let label = format!("{}%", (percent * 100.0).round());
            cr.move_to(cx - 26.0, cy - radius / 3.0);
            let _ = cr.show_text(&label);
        }
    });
    gauge_card.append(&gauge);
    flow.append(&gauge_card);

    // 8. Study now (dark card).
    let study_card = card("dark-card", 250);
    study_card.append(&title_row("Study now", "play", "#ffffff"));
    let recent = sources::most_recent(conn).ok().flatten().and_then(|id| sources::list(conn).ok().and_then(|all| all.into_iter().find(|s| s.id == id)));
    let subtitle = recent.as_ref().map(|s| s.title.clone()).unwrap_or_else(|| "Add a source in the Library first.".to_string());
    study_card.append(&gtk::Label::builder().label(&subtitle).halign(gtk::Align::Start).xalign(0.0).wrap(true).css_classes(vec!["dim-label"]).build());
    let go = gtk::Button::builder().label("Start studying").halign(gtk::Align::Start).margin_top(8).css_classes(vec!["soft-button"]).build();
    go.connect_clicked({
        let (hub, window, goto) = (hub.clone(), window.clone(), goto.clone());
        move |_| match &recent {
            Some(source) => study::show(&hub, &window, source),
            None => goto("library"),
        }
    });
    study_card.append(&go);
    flow.append(&study_card);
}
