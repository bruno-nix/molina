//! window.rs - the main window: a sidebar on the left and the page on the right.
//!
//! Sidebar sections follow the design you shared:
//!   MENU:    Dashboard, Library, Calendar, Practice, Progress, Reports
//!   GENERAL: Settings, Help
//! In a narrow window the sidebar hides behind a menu button (a "breakpoint").
//! Timers in this file: import extension reports (20 s), reminders (60 s),
//! calendar sync (30 min). It also writes state.json for the VS Code extension.

use super::{calendar as calendar_page, chat, dashboard, help, learn, library, practice, progress, reports, settings as settings_page, setup, theme};
use crate::{db, hub::Hub, icons, inbox, reminders, sessions, settings, state};
use adw::prelude::*;
use gtk4 as gtk;
use gtk::glib;
use libadwaita as adw;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// (page id, label, icon)
const MENU: [(&str, &str, &str); 8] = [
    ("dashboard", "Dashboard", "dashboard"),
    ("library", "Library", "library"),
    ("learn", "Learn", "cards"),
    ("chat", "Chat", "chat"),
    ("calendar", "Calendar", "calendar"),
    ("practice", "Practice", "practice"),
    ("progress", "Progress", "progress"),
    ("reports", "Reports", "reports"),
];
const GENERAL: [(&str, &str, &str); 2] = [("settings", "Settings", "settings"), ("help", "Help", "help")];

const APP_ICON: &str = "io.github.brunonix.Molina";

/// Makes the app icon available to GTK (so the window and task bar show it).
fn install_app_icon() {
    let base = db::data_dir().join("icons");
    let dir = base.join("hicolor/256x256/apps");
    if std::fs::create_dir_all(&dir).is_ok() {
        let _ = std::fs::write(dir.join(format!("{APP_ICON}.png")), include_bytes!("../../data/icons/molina-256.png"));
    }
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::IconTheme::for_display(&display).add_search_path(&base);
    }
    gtk::Window::set_default_icon_name(APP_ICON);
}

/// The small logo shown at the top of the sidebar.
fn logo() -> gtk::Image {
    let bytes = glib::Bytes::from_static(include_bytes!("../../data/icons/molina-128.png"));
    match gtk::gdk::Texture::from_bytes(&bytes) {
        Ok(texture) => {
            let image = gtk::Image::from_paintable(Some(&texture));
            image.set_pixel_size(40);
            image
        }
        Err(_) => gtk::Image::new(),
    }
}

/// Builds the main window and shows it.
pub fn build(app: &adw::Application, hub: Rc<Hub>) {
    theme::load();
    install_app_icon();

    // Developer option: MOLINA_SIZE=420x800 opens the window at that size.
    let (width, height) = std::env::var("MOLINA_SIZE")
        .ok()
        .and_then(|v| v.split_once('x').map(|(w, h)| (w.parse().unwrap_or(1120), h.parse().unwrap_or(720))))
        .unwrap_or((1120, 720));
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Molina")
        .default_width(width)
        .default_height(height)
        .width_request(340)
        .build();

    // "goto" is needed by pages that are built before the sidebar exists,
    // so it starts empty and is filled in below.
    let goto_cell: Rc<RefCell<Option<Rc<dyn Fn(&str)>>>> = Rc::new(RefCell::new(None));
    let goto: Rc<dyn Fn(&str)> = Rc::new({
        let cell = goto_cell.clone();
        move |id| {
            let f = cell.borrow().clone();
            if let Some(f) = f {
                f(id)
            }
        }
    });

    // ---------------- Pages ----------------
    let stack = adw::ViewStack::new();
    stack.add_named(&dashboard::build(&hub, &window, goto.clone()), Some("dashboard"));
    stack.add_named(&library::build(&hub, &window), Some("library"));
    stack.add_named(&learn::build(&hub, &window), Some("learn"));
    stack.add_named(&chat::build(&hub, &window), Some("chat"));
    stack.add_named(&calendar_page::build(&hub, &window), Some("calendar"));
    stack.add_named(&practice::build(&hub), Some("practice"));
    stack.add_named(&progress::build(&hub), Some("progress"));
    stack.add_named(&reports::build(&hub, &window), Some("reports"));
    stack.add_named(&settings_page::build(&hub, app, &window), Some("settings"));
    stack.add_named(&help::build(&hub, &window), Some("help"));

    // ---------------- Sidebar ----------------
    let brand = gtk::Box::builder().spacing(10).margin_top(16).margin_bottom(6).margin_start(14).build();
    brand.append(&logo());
    brand.append(&gtk::Label::builder().label("Molina").css_classes(vec!["title-3"]).build());

    let menu_list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::Single).css_classes(vec!["nav-list"]).build();
    let general_list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::Single).css_classes(vec!["nav-list"]).build();

    // Remember every row so "goto" can select the right one.
    let rows: Rc<RefCell<Vec<(String, String, gtk::ListBox, gtk::ListBoxRow)>>> = Rc::new(RefCell::new(Vec::new()));
    for (list, items) in [(&menu_list, MENU.as_slice()), (&general_list, GENERAL.as_slice())] {
        for (id, label, icon) in items {
            let line = gtk::Box::builder().spacing(12).margin_top(8).margin_bottom(8).margin_start(8).build();
            line.append(&icons::image(icon, 18, "#2e9e62"));
            line.append(&gtk::Label::builder().label(*label).halign(gtk::Align::Start).build());
            let row = gtk::ListBoxRow::builder().child(&line).build();
            row.set_widget_name(id);
            list.append(&row);
            rows.borrow_mut().push((id.to_string(), label.to_string(), list.clone(), row));
        }
    }

    // A small card at the bottom of the sidebar with your streak.
    let streak_card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).margin_start(12).margin_end(12).margin_bottom(12).css_classes(vec!["dark-card"]).build();
    let streak_title = gtk::Label::builder().halign(gtk::Align::Start).css_classes(vec!["card-title"]).build();
    let streak_sub = gtk::Label::builder().halign(gtk::Align::Start).css_classes(vec!["dim-label", "caption"]).build();
    streak_card.append(&streak_title);
    streak_card.append(&streak_sub);

    let sidebar = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
    sidebar.append(&brand);
    sidebar.append(&gtk::Label::builder().label("MENU").halign(gtk::Align::Start).css_classes(vec!["nav-caption"]).build());
    sidebar.append(&menu_list);
    sidebar.append(&gtk::Label::builder().label("GENERAL").halign(gtk::Align::Start).css_classes(vec!["nav-caption"]).build());
    sidebar.append(&general_list);
    sidebar.append(&gtk::Box::builder().vexpand(true).build());
    sidebar.append(&streak_card);

    // ---------------- Content ----------------
    let title = adw::WindowTitle::new("Dashboard", "");
    let header = adw::HeaderBar::builder().title_widget(&title).build();
    let toggle = gtk::ToggleButton::builder().icon_name("sidebar-show-symbolic").tooltip_text("Menu").build();
    header.pack_start(&toggle);
    let add_button = gtk::Button::builder().tooltip_text("Add a study source").build();
    add_button.set_child(Some(&icons::image("plus", 18, "#2e9e62")));
    add_button.set_visible(false);
    add_button.connect_clicked({
        let (window, hub) = (window.clone(), hub.clone());
        move |_| library::add_source(&window, &hub)
    });
    header.pack_end(&add_button);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&stack));

    // A second way to navigate: a bar at the top with big touch-friendly buttons.
    // Settings > "Menu position" chooses between this and the side bar.
    let top_buttons: Rc<RefCell<Vec<(String, gtk::ToggleButton)>>> = Rc::new(RefCell::new(Vec::new()));
    let top_row = gtk::Box::builder().spacing(6).margin_top(6).margin_bottom(6).margin_start(8).margin_end(8).build();
    let mut leader: Option<gtk::ToggleButton> = None;
    for (id, label, icon) in MENU.iter().chain(GENERAL.iter()) {
        let content = gtk::Box::builder().spacing(8).build();
        content.append(&icons::image(icon, 20, "#2e9e62"));
        content.append(&gtk::Label::new(Some(label)));
        let button = gtk::ToggleButton::builder().child(&content).css_classes(vec!["flat".to_string(), "top-nav-button".to_string()]).build();
        if let Some(first) = &leader {
            button.set_group(Some(first));
        } else {
            leader = Some(button.clone());
        }
        top_row.append(&button);
        top_buttons.borrow_mut().push((id.to_string(), button));
    }
    let top_scroller = gtk::ScrolledWindow::builder().child(&top_row).hscrollbar_policy(gtk::PolicyType::Automatic).vscrollbar_policy(gtk::PolicyType::Never).visible(false).build();
    toolbar.add_top_bar(&top_scroller);

    let split = adw::OverlaySplitView::builder()
        .sidebar(&sidebar)
        .content(&toolbar)
        .min_sidebar_width(220.0)
        .max_sidebar_width(250.0)
        .sidebar_width_fraction(0.2)
        .build();
    window.set_content(Some(&split));

    // In a narrow window the sidebar hides behind the menu button.
    let breakpoint = adw::Breakpoint::new(adw::BreakpointCondition::parse("max-width: 820sp").expect("valid condition"));
    breakpoint.add_setter(&split, "collapsed", &true.to_value());
    window.add_breakpoint(breakpoint);
    split.bind_property("show-sidebar", &toggle, "active").bidirectional().sync_create().build();
    let top_mode = Rc::new(Cell::new(false));
    let update_toggle = {
        let (split, toggle, top_mode) = (split.clone(), toggle.clone(), top_mode.clone());
        move || toggle.set_visible(split.is_collapsed() && !top_mode.get())
    };
    update_toggle();
    split.connect_collapsed_notify({
        let update_toggle = update_toggle.clone();
        move |_| update_toggle()
    });

    // ---------------- Navigation ----------------
    let busy = Rc::new(Cell::new(false)); // stops select -> goto -> select loops
    let top_buttons_for_goto = top_buttons.clone();
    let real_goto: Rc<dyn Fn(&str)> = {
        let (stack, rows, title, split, add_button, busy) = (stack.clone(), rows.clone(), title.clone(), split.clone(), add_button.clone(), busy.clone());
        Rc::new(move |id: &str| {
            if busy.get() {
                return;
            }
            busy.set(true);
            stack.set_visible_child_name(id);
            for (row_id, label, list, row) in rows.borrow().iter() {
                if row_id == id {
                    list.select_row(Some(row));
                    title.set_title(label);
                } else {
                    // Only one row is selected across both lists.
                    if list.selected_row().as_ref() == Some(row) {
                        list.unselect_row(row);
                    }
                }
            }
            for (tid, button) in top_buttons_for_goto.borrow().iter() {
                if tid == id {
                    button.set_active(true);
                }
            }
            add_button.set_visible(id == "library");
            if split.is_collapsed() {
                split.set_show_sidebar(false);
            }
            busy.set(false);
        })
    };
    *goto_cell.borrow_mut() = Some(real_goto.clone());
    for list in [&menu_list, &general_list] {
        list.connect_row_selected({
            let goto = goto.clone();
            move |_, row| {
                if let Some(row) = row {
                    goto(&row.widget_name());
                }
            }
        });
    }
    // The top buttons also navigate.
    for (id, button) in top_buttons.borrow().iter() {
        let (goto, id) = (goto.clone(), id.clone());
        button.connect_toggled(move |b| {
            if b.is_active() {
                goto(&id);
            }
        });
    }
    goto(&std::env::var("MOLINA_START_TAB").unwrap_or_else(|_| "dashboard".to_string()));

    // Side bar or top bar, from Settings. Applied now and whenever Settings change.
    let apply_layout: Rc<dyn Fn()> = {
        let (hub, sidebar, top_scroller, split, top_mode, update_toggle) = (hub.clone(), sidebar.clone(), top_scroller.clone(), split.clone(), top_mode.clone(), update_toggle.clone());
        Rc::new(move || {
            let top = settings::get(&hub.conn, "nav_layout").ok().flatten().as_deref() == Some("top");
            top_mode.set(top);
            sidebar.set_visible(!top);
            top_scroller.set_visible(top);
            if top {
                split.set_show_sidebar(false);
            }
            update_toggle();
        })
    };
    apply_layout();
    hub.listen({
        let apply_layout = apply_layout.clone();
        move || apply_layout()
    });

    // ---------------- Streak card and shared state ----------------
    let update_side = {
        let (hub, streak_title, streak_sub) = (hub.clone(), streak_title.clone(), streak_sub.clone());
        move || {
            let days = sessions::current_streak(&hub.conn).unwrap_or(0);
            let minutes = sessions::minutes_today(&hub.conn).unwrap_or(0);
            streak_title.set_label(&format!("{days} day streak"));
            streak_sub.set_label(&format!("{minutes} min studied today"));
            // Share a summary with the VS Code extension.
            state::write(&hub.conn);
        }
    };
    update_side();
    hub.listen(update_side);

    // ---------------- Timers ----------------
    let _ = inbox::import_all(&hub.conn);
    glib::timeout_add_seconds_local(20, {
        let hub = hub.clone();
        move || {
            if inbox::import_all(&hub.conn).unwrap_or(0) > 0 {
                hub.changed();
            }
            glib::ControlFlow::Continue
        }
    });
    glib::timeout_add_seconds_local_once(5, {
        let (app, hub) = (app.clone(), hub.clone());
        move || check_reminders(&app, &hub)
    });
    glib::timeout_add_seconds_local(60, {
        let (app, hub) = (app.clone(), hub.clone());
        move || {
            check_reminders(&app, &hub);
            glib::ControlFlow::Continue
        }
    });
    glib::timeout_add_seconds_local_once(8, {
        let hub = hub.clone();
        move || settings_page::sync_all(&hub)
    });
    glib::timeout_add_seconds_local(1800, {
        let hub = hub.clone();
        move || {
            settings_page::sync_all(&hub);
            glib::ControlFlow::Continue
        }
    });

    window.present();

    // First run: show the guided setup.
    if !settings::onboarded(&hub.conn) {
        let (window, hub) = (window.clone(), hub.clone());
        glib::idle_add_local_once(move || setup::onboarding(&window, &hub));
    }
}

/// Sends the daily reminder and the "goal reached" message when needed.
fn check_reminders(app: &adw::Application, hub: &Hub) {
    let conn = &hub.conn;
    let today = sessions::today(conn).unwrap_or_default();
    let now: String = conn.query_row("SELECT strftime('%H:%M', 'now', 'localtime')", [], |r| r.get(0)).unwrap_or_default();
    let minutes = sessions::minutes_today(conn).unwrap_or(0);
    let goal = settings::goal_minutes(conn);
    let streak = sessions::current_streak(conn).unwrap_or(0);

    // Daily reminder.
    let time = settings::reminder_time(conn);
    let last_reminder = settings::get(conn, "last_reminder").ok().flatten().unwrap_or_default();
    let reminder = reminders::Reminder {
        enabled: settings::get_bool(conn, "reminder_enabled", true),
        time: &time,
        now: &now,
        minutes_today: minutes,
        goal,
        last_sent: &last_reminder,
        today: &today,
    };
    if reminders::should_remind(&reminder) {
        let body = format!("You studied {minutes} of {goal} minutes today. Keep your {streak} day streak alive!");
        settings_page::notify(app, "reminder", "Time to study", &body);
        let _ = settings::set(conn, "last_reminder", &today);
    }

    // Goal reached.
    let last_goal = settings::get(conn, "last_goal_notice").ok().flatten().unwrap_or_default();
    if reminders::goal_reached(settings::get_bool(conn, "notify_goal", true), minutes, goal, &last_goal, &today) {
        settings_page::notify(app, "goal", "Goal reached", &format!("You studied {minutes} minutes today. Well done!"));
        let _ = settings::set(conn, "last_goal_notice", &today);
    }
}
