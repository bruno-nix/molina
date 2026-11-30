//! calendar.rs - the Calendar page.
//!
//! Two layouts share the same data:
//!   - WIDE (big window): a month picker on the left and a week on the right,
//!     with one column per day (like a desktop calendar).
//!   - NARROW (small window or phone-sized): a list of coloured day cards,
//!     one per day, with a big date.
//! A "breakpoint" switches between them when the window gets narrow.
//!
//! Events come from your own entries, linked calendars (Google, Outlook ...),
//! your study sessions, practice projects and review results.

use crate::{calendar, dates, hub::Hub, icons};
use adw::prelude::*;
use gtk4 as gtk;
use gtk::glib;
use libadwaita as adw;
use std::cell::RefCell;
use std::rc::Rc;

/// The page's own state: which day is selected.
struct State {
    selected: String,
}

/// Builds the Calendar page.
pub fn build(hub: &Rc<Hub>, window: &adw::ApplicationWindow) -> gtk::Widget {
    let today = crate::sessions::today(&hub.conn).unwrap_or_else(|_| "2026-01-01".to_string());
    let state = Rc::new(RefCell::new(State { selected: today.clone() }));

    // ---------------- WIDE layout ----------------
    let month_calendar = gtk::Calendar::builder().build();
    let wide_title = gtk::Label::builder().halign(gtk::Align::Start).hexpand(true).css_classes(vec!["title-2"]).build();
    let week_row = gtk::Box::builder().spacing(8).homogeneous(true).build();
    let week_columns = gtk::Box::builder().spacing(8).homogeneous(true).vexpand(true).build();

    let prev = nav_button("left", "Previous week");
    let next = nav_button("right", "Next week");
    let today_btn = gtk::Button::builder().label("Today").css_classes(vec!["pill"]).build();
    let add_wide = gtk::Button::builder().label("Add event").css_classes(vec!["suggested-action", "pill"]).build();

    let top = gtk::Box::builder().spacing(8).build();
    top.append(&wide_title);
    top.append(&prev);
    top.append(&today_btn);
    top.append(&next);

    let week_card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).css_classes(vec!["molina-card"]).hexpand(true).build();
    week_card.append(&top);
    week_card.append(&week_row);
    week_card.append(&gtk::ScrolledWindow::builder().child(&week_columns).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build());

    let legend = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).margin_top(8).build();
    for (css, label) in [("chip-study", "Study sessions"), ("chip-task", "Projects and tasks"), ("chip-review", "Reviews"), ("chip-event", "Your events"), ("chip-imported", "Linked calendars")] {
        let row = gtk::Box::builder().spacing(8).build();
        let dot = gtk::Box::builder().css_classes(vec!["legend-dot".to_string(), css.to_string()]).valign(gtk::Align::Center).build();
        row.append(&dot);
        row.append(&gtk::Label::builder().label(label).halign(gtk::Align::Start).css_classes(vec!["caption"]).build());
        legend.append(&row);
    }
    let side = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).width_request(240).build();
    let side_card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).css_classes(vec!["molina-card"]).build();
    side_card.append(&month_calendar);
    side_card.append(&legend);
    side.append(&side_card);
    side.append(&add_wide);

    let wide = gtk::Box::builder().spacing(12).margin_top(16).margin_bottom(16).margin_start(16).margin_end(16).build();
    wide.append(&side);
    wide.append(&week_card);

    // ---------------- NARROW layout ----------------
    let narrow_title = gtk::Label::builder().halign(gtk::Align::Start).hexpand(true).css_classes(vec!["title-2"]).build();
    let prev_n = nav_button("left", "Earlier");
    let next_n = nav_button("right", "Later");
    let today_n = gtk::Button::builder().label("Today").css_classes(vec!["pill"]).build();
    let add_narrow = gtk::Button::builder().icon_name("list-add-symbolic").tooltip_text("Add event").css_classes(vec!["circular", "suggested-action"]).build();
    let top_n = gtk::Box::builder().spacing(6).build();
    top_n.append(&narrow_title);
    top_n.append(&prev_n);
    top_n.append(&today_n);
    top_n.append(&next_n);
    top_n.append(&add_narrow);
    let day_list = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).build();
    let narrow = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).margin_top(12).margin_bottom(16).margin_start(12).margin_end(12).build();
    narrow.append(&top_n);
    narrow.append(&gtk::ScrolledWindow::builder().child(&day_list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build());

    // ---------------- Stack + breakpoint ----------------
    // Not homogeneous: otherwise the hidden wide layout forces the narrow one to be wide too.
    let stack = gtk::Stack::builder().hhomogeneous(false).vhomogeneous(false).build();
    stack.add_named(&wide, Some("wide"));
    stack.add_named(&narrow, Some("narrow"));
    let bin = adw::BreakpointBin::builder().width_request(320).height_request(300).child(&stack).build();
    let breakpoint = adw::Breakpoint::new(adw::BreakpointCondition::parse("max-width: 960sp").expect("valid condition"));
    breakpoint.add_setter(&stack, "visible-child-name", &"narrow".to_value());
    bin.add_breakpoint(breakpoint);

    // ---------------- Drawing the data ----------------
    let redraw: Rc<dyn Fn()> = {
        let (hub, window, state) = (hub.clone(), window.clone(), state.clone());
        let (wide_title, week_row, week_columns, month_calendar) = (wide_title.clone(), week_row.clone(), week_columns.clone(), month_calendar.clone());
        let (narrow_title, day_list) = (narrow_title.clone(), day_list.clone());
        // `me` lets the drawing code call itself again after a click.
        let me: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
        let me2 = me.clone();
        let f: Rc<dyn Fn()> = Rc::new(move || {
            let again = me2.borrow().clone();
            let selected = state.borrow().selected.clone();
            let Some(again) = again else { return };
            draw_wide(&hub, &selected, &wide_title, &week_row, &week_columns, &month_calendar, &state, &again, &window);
            draw_narrow(&hub, &selected, &narrow_title, &day_list);
        });
        *me.borrow_mut() = Some(f.clone());
        f
    };
    redraw();
    hub.listen({
        let redraw = redraw.clone();
        move || redraw()
    });

    // ---------------- Buttons ----------------
    let shift = |state: &Rc<RefCell<State>>, days: i64| {
        let mut s = state.borrow_mut();
        if let Some(d) = dates::add_days(&s.selected, days) {
            s.selected = d;
        }
    };
    for (button, days, redraw, state) in [
        (&prev, -7, redraw.clone(), state.clone()),
        (&next, 7, redraw.clone(), state.clone()),
        (&prev_n, -14, redraw.clone(), state.clone()),
        (&next_n, 14, redraw.clone(), state.clone()),
    ] {
        button.connect_clicked(move |_| {
            shift(&state, days);
            redraw();
        });
    }
    for button in [&today_btn, &today_n] {
        let (state, redraw, today) = (state.clone(), redraw.clone(), today.clone());
        button.connect_clicked(move |_| {
            state.borrow_mut().selected = today.clone();
            redraw();
        });
    }
    month_calendar.connect_day_selected({
        let (state, redraw) = (state.clone(), redraw.clone());
        move |cal| {
            let d = cal.date();
            let text = format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day_of_month());
            if state.borrow().selected != text {
                state.borrow_mut().selected = text;
                redraw();
            }
        }
    });
    for button in [&add_wide, &add_narrow] {
        let (hub, window, state) = (hub.clone(), window.clone(), state.clone());
        button.connect_clicked(move |_| add_dialog(&window, &hub, &state.borrow().selected));
    }

    bin.upcast()
}

/// A flat round arrow button.
fn nav_button(icon: &str, tip: &str) -> gtk::Button {
    let b = gtk::Button::builder().tooltip_text(tip).css_classes(vec!["circular"]).build();
    b.set_child(Some(&icons::image(icon, 16, "#2e9e62")));
    b
}

/// One coloured event box. Your own events get a small delete button.
fn chip(hub: &Rc<Hub>, e: &calendar::Event) -> gtk::Widget {
    let outer = gtk::Box::builder().spacing(4).css_classes(vec!["chip".to_string(), format!("chip-{}", e.kind)]).build();
    let text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).build();
    text.append(&gtk::Label::builder().label(&e.title).halign(gtk::Align::Start).xalign(0.0).wrap(true).css_classes(vec!["chip-title"]).build());
    let time = match (e.start.is_empty(), e.end.is_empty()) {
        (true, _) => String::new(),
        (false, true) => e.start.clone(),
        (false, false) => format!("{} - {}", e.start, e.end),
    };
    let detail = [time, e.notes.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    if !detail.is_empty() {
        text.append(&gtk::Label::builder().label(&detail).halign(gtk::Align::Start).xalign(0.0).wrap(true).css_classes(vec!["chip-time"]).build());
    }
    outer.append(&text);

    // Only events you created can be deleted (id > 0 and not imported).
    if e.id > 0 && e.kind != "imported" {
        let delete = gtk::Button::builder().tooltip_text("Delete").valign(gtk::Align::Start).css_classes(vec!["flat", "circular"]).build();
        delete.set_child(Some(&icons::image("close", 12, "#1c2b22")));
        let (hub, id) = (hub.clone(), e.id);
        delete.connect_clicked(move |_| {
            let _ = calendar::delete_event(&hub.conn, id);
            hub.changed();
        });
        outer.append(&delete);
    }
    outer.upcast()
}

/// Removes every child of a box.
fn clear(b: &gtk::Box) {
    while let Some(child) = b.first_child() {
        b.remove(&child);
    }
}

/// Fills the wide layout: week header, seven day columns and the month picker.
#[allow(clippy::too_many_arguments)]
fn draw_wide(
    hub: &Rc<Hub>,
    selected: &str,
    title: &gtk::Label,
    head: &gtk::Box,
    columns: &gtk::Box,
    month_calendar: &gtk::Calendar,
    state: &Rc<RefCell<State>>,
    redraw: &Rc<dyn Fn()>,
    _window: &adw::ApplicationWindow,
) {
    let start = dates::week_start(selected).unwrap_or_else(|| selected.to_string());
    let end = dates::add_days(&start, 6).unwrap_or_else(|| start.clone());
    let month_name = dates::month_of(selected).map(|m| dates::MONTHS[m - 1]).unwrap_or("");
    title.set_label(&format!("{month_name} {}", selected.get(0..4).unwrap_or("")));

    // Keep the small month picker on the selected day (without re-triggering a redraw).
    if let (Ok(y), Some(m), Some(d)) = (selected[0..4].parse::<i32>(), dates::month_of(selected), dates::day_of(selected)) {
        if let Ok(dt) = glib::DateTime::from_local(y, m as i32, d as i32, 0, 0, 0.0) {
            month_calendar.select_day(&dt);
        }
    }

    let events = calendar::events_between(&hub.conn, &start, &end).unwrap_or_default();
    month_calendar.clear_marks();
    for e in &events {
        if dates::month_of(&e.day) == dates::month_of(selected) {
            if let Some(d) = dates::day_of(&e.day) {
                month_calendar.mark_day(d as u32);
            }
        }
    }

    clear(head);
    clear(columns);
    for i in 0..7 {
        let day = dates::add_days(&start, i).unwrap_or_default();
        let is_selected = day == selected;

        // Header button: weekday name + big date number.
        let button = gtk::Button::builder().css_classes(vec!["flat"]).build();
        let inner = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(vec!["day-head".to_string()]).build();
        if is_selected {
            inner.add_css_class("selected");
        }
        inner.append(&gtk::Label::builder().label(&dates::WEEKDAYS[i as usize][..3]).css_classes(vec!["caption"]).build());
        inner.append(&gtk::Label::builder().label(&dates::day_of(&day).unwrap_or(0).to_string()).css_classes(vec!["day-num"]).build());
        button.set_child(Some(&inner));
        let (state, redraw) = (state.clone(), redraw.clone());
        let day_for_click = day.clone();
        button.connect_clicked(move |_| {
            state.borrow_mut().selected = day_for_click.clone();
            redraw();
        });
        head.append(&button);

        // Column of events for that day.
        let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).valign(gtk::Align::Start).build();
        for e in events.iter().filter(|e| e.day == day) {
            col.append(&chip(hub, e));
        }
        columns.append(&col);
    }
}

/// Fills the narrow layout: one coloured card per day for two weeks.
fn draw_narrow(hub: &Rc<Hub>, selected: &str, title: &gtk::Label, list: &gtk::Box) {
    let month_name = dates::month_of(selected).map(|m| dates::MONTHS[m - 1]).unwrap_or("");
    title.set_label(month_name);
    clear(list);

    let start = selected.to_string();
    let end = dates::add_days(&start, 13).unwrap_or_else(|| start.clone());
    let events = calendar::events_between(&hub.conn, &start, &end).unwrap_or_default();
    let colours = ["day-a", "day-b", "day-c", "day-d"];

    for i in 0..14 {
        let day = dates::add_days(&start, i).unwrap_or_default();
        let card = gtk::Box::builder().spacing(14).css_classes(vec!["day-card".to_string(), colours[(i % 4) as usize].to_string()]).build();

        let date_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::Start).build();
        date_box.append(&gtk::Label::builder().label(dates::WEEKDAYS[dates::weekday(&day).unwrap_or(0) as usize]).halign(gtk::Align::Start).css_classes(vec!["caption"]).build());
        date_box.append(&gtk::Label::builder().label(&dates::day_of(&day).unwrap_or(0).to_string()).halign(gtk::Align::Start).css_classes(vec!["day-big"]).build());
        date_box.append(&gtk::Label::builder().label(&dates::MONTHS[dates::month_of(&day).unwrap_or(1) - 1].to_uppercase()).halign(gtk::Align::Start).css_classes(vec!["heading"]).build());
        card.append(&date_box);

        let items = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).hexpand(true).build();
        let todays: Vec<&calendar::Event> = events.iter().filter(|e| e.day == day).collect();
        if todays.is_empty() {
            items.append(&gtk::Label::builder().label("Nothing planned").halign(gtk::Align::Start).css_classes(vec!["caption"]).opacity(0.6).build());
        }
        for e in todays {
            items.append(&chip(hub, e));
        }
        card.append(&items);
        list.append(&card);
    }
}

/// The "add event" dialog.
fn add_dialog(window: &adw::ApplicationWindow, hub: &Rc<Hub>, day: &str) {
    let title = adw::EntryRow::builder().title("Title").build();
    let date = adw::EntryRow::builder().title("Date (YYYY-MM-DD)").text(day).build();
    let start = adw::EntryRow::builder().title("Start (HH:MM, optional)").build();
    let end = adw::EntryRow::builder().title("End (HH:MM, optional)").build();
    let kind = adw::ComboRow::builder().title("Type").model(&gtk::StringList::new(&["Task", "Study plan", "Event"])).build();

    let group = adw::PreferencesGroup::new();
    for row in [title.upcast_ref::<gtk::Widget>(), date.upcast_ref(), start.upcast_ref(), end.upcast_ref(), kind.upcast_ref()] {
        group.add(row);
    }
    let message = gtk::Label::builder().css_classes(vec!["error"]).wrap(true).build();

    let cancel = gtk::Button::builder().label("Cancel").css_classes(vec!["destructive-action", "pill"]).build();
    let save = gtk::Button::builder().label("Add").css_classes(vec!["suggested-action", "pill"]).build();
    let buttons = gtk::Box::builder().spacing(12).halign(gtk::Align::Center).build();
    buttons.append(&cancel);
    buttons.append(&save);

    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(14).margin_top(12).margin_bottom(18).margin_start(18).margin_end(18).build();
    content.append(&group);
    content.append(&message);
    content.append(&buttons);

    let dialog = adw::Dialog::builder().title("Add to calendar").content_width(420).child(&content).build();
    cancel.connect_clicked({
        let dialog = dialog.clone();
        move |_| {
            dialog.close();
        }
    });
    save.connect_clicked({
        let (hub, dialog) = (hub.clone(), dialog.clone());
        move |_| {
            let name = title.text().trim().to_string();
            let day = date.text().trim().to_string();
            let (s, e) = (start.text().trim().to_string(), end.text().trim().to_string());
            let valid_time = |t: &str| t.is_empty() || (t.len() == 5 && t.get(2..3) == Some(":") && t[0..2].parse::<u32>().is_ok_and(|h| h < 24) && t[3..5].parse::<u32>().is_ok_and(|m| m < 60));
            if name.is_empty() {
                message.set_label("Please type a title.");
            } else if dates::day_number(&day).is_none() || day.len() != 10 {
                message.set_label("The date must look like 2026-12-31.");
            } else if !valid_time(&s) || !valid_time(&e) {
                message.set_label("Times must look like 09:30.");
            } else {
                let kind_name = match kind.selected() {
                    1 => "study",
                    2 => "event",
                    _ => "task",
                };
                let _ = calendar::add_event(&hub.conn, &name, &day, &s, &e, kind_name, "");
                hub.changed();
                dialog.close();
            }
        }
    });
    dialog.present(window);
}
