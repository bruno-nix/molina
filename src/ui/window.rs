//! window.rs - the main window with five tabs:
//! Library, Practice, Progress, Reports and Settings.
//! The top bar also shows your streak and minutes studied today.
//! A timer checks every minute whether to send a reminder.

use super::{library, practice, progress, reports, settings as settings_page};
use crate::{hub::Hub, inbox, reminders, sessions, settings};
use adw::prelude::*;
use gtk4 as gtk;
use gtk::glib;
use libadwaita as adw;
use std::rc::Rc;

/// Builds the main window and shows it.
pub fn build(app: &adw::Application, hub: Rc<Hub>) {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Molina")
        .default_width(900)
        .default_height(640)
        .build();

    // The tabs.
    let stack = adw::ViewStack::new();
    stack.add_titled_with_icon(&library::build(&hub, &window), Some("library"), "Library", "accessories-dictionary-symbolic");
    stack.add_titled_with_icon(&practice::build(&hub), Some("practice"), "Practice", "document-edit-symbolic");
    stack.add_titled_with_icon(&progress::build(&hub), Some("progress"), "Progress", "view-statistics-symbolic");
    stack.add_titled_with_icon(&reports::build(&hub, &window), Some("reports"), "Reports", "x-office-spreadsheet-symbolic");
    stack.add_titled_with_icon(&settings_page::build(&hub, app), Some("settings"), "Settings", "emblem-system-symbolic");

    // Developer option: MOLINA_START_TAB=progress cargo run  opens that tab first.
    if let Ok(tab) = std::env::var("MOLINA_START_TAB") {
        stack.set_visible_child_name(&tab);
    }

    // The tab switcher lives in the top bar.
    let switcher = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).build();
    let header = adw::HeaderBar::builder().title_widget(&switcher).build();

    // "+" button, only useful on the Library tab.
    let add_button = gtk::Button::builder().icon_name("list-add-symbolic").tooltip_text("Add a study source").build();
    add_button.connect_clicked({
        let (window, hub) = (window.clone(), hub.clone());
        move |_| library::add_source(&window, &hub)
    });
    header.pack_start(&add_button);
    stack.connect_visible_child_name_notify({
        let add_button = add_button.clone();
        move |s| add_button.set_visible(s.visible_child_name().as_deref() == Some("library"))
    });

    // Streak text on the right side of the top bar.
    let streak = gtk::Label::builder().css_classes(vec!["dim-label"]).build();
    header.pack_end(&streak);
    update_streak(&hub, &streak);
    hub.listen({
        let (hub, streak) = (hub.clone(), streak.clone());
        move || update_streak(&hub, &streak)
    });

    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&stack));
    window.set_content(Some(&view));

    // Check for reports from the VS Code extension now and every 20 seconds.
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

    // Check reminders shortly after start and then every minute.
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

    window.present();
}

/// Shows "3 day streak · 25 min today".
fn update_streak(hub: &Hub, label: &gtk::Label) {
    let days = sessions::current_streak(&hub.conn).unwrap_or(0);
    let minutes = sessions::minutes_today(&hub.conn).unwrap_or(0);
    label.set_label(&format!("{days} day streak · {minutes} min today"));
}

/// Sends the daily reminder and the "goal reached" message when needed.
fn check_reminders(app: &adw::Application, hub: &Hub) {
    let conn = &hub.conn;
    let today = sessions::today(conn).unwrap_or_default();
    let now: String = conn
        .query_row("SELECT strftime('%H:%M', 'now', 'localtime')", [], |r| r.get(0))
        .unwrap_or_default();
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
