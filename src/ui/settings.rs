//! settings.rs - the Settings tab.
//!
//! GitHub username, daily goal, reminder time and notifications.
//! Every change is saved right away in the database.

use crate::{db, hub::Hub, settings};
use adw::prelude::*;
use gtk4 as gtk;
use gtk::gio;
use libadwaita as adw;
use std::rc::Rc;

/// Sends a desktop notification.
pub fn notify(app: &adw::Application, id: &str, title: &str, body: &str) {
    let notification = gio::Notification::new(title);
    notification.set_body(Some(body));
    app.send_notification(Some(id), &notification);
}

/// Builds the Settings page.
pub fn build(hub: &Rc<Hub>, app: &adw::Application) -> gtk::Widget {
    let page = adw::PreferencesPage::new();

    // --- GitHub ---
    let user = adw::EntryRow::builder()
        .title("Your GitHub username")
        .text(settings::github_user(&hub.conn))
        .build();
    user.connect_changed({
        let hub = hub.clone();
        move |row| {
            let _ = settings::set(&hub.conn, "github_user", row.text().trim());
        }
    });
    let github = adw::PreferencesGroup::builder()
        .title("GitHub")
        .description("Used to review your projects in your public molina-practice repo.")
        .build();
    github.add(&user);
    page.add(&github);

    // --- Daily goal ---
    let goal = adw::SpinRow::with_range(5.0, 600.0, 5.0);
    goal.set_title("Daily goal (minutes)");
    goal.set_value(settings::goal_minutes(&hub.conn) as f64);
    goal.connect_value_notify({
        let hub = hub.clone();
        move |row| {
            let _ = settings::set(&hub.conn, "goal_minutes", &(row.value() as i64).to_string());
            hub.changed();
        }
    });
    let goals = adw::PreferencesGroup::builder().title("Goal").build();
    goals.add(&goal);
    page.add(&goals);

    // --- Reminders ---
    let remind = adw::SwitchRow::builder()
        .title("Daily reminder")
        .subtitle("A notification if you have not reached your goal by this time.")
        .active(settings::get_bool(&hub.conn, "reminder_enabled", true))
        .build();
    remind.connect_active_notify({
        let hub = hub.clone();
        move |row| {
            let _ = settings::set_bool(&hub.conn, "reminder_enabled", row.is_active());
        }
    });
    let hour = adw::SpinRow::with_range(0.0, 23.0, 1.0);
    hour.set_title("Reminder hour");
    hour.set_value(settings::get_i64(&hub.conn, "reminder_hour", 20) as f64);
    hour.connect_value_notify({
        let hub = hub.clone();
        move |row| {
            let _ = settings::set(&hub.conn, "reminder_hour", &(row.value() as i64).to_string());
        }
    });
    let minute = adw::SpinRow::with_range(0.0, 55.0, 5.0);
    minute.set_title("Reminder minute");
    minute.set_value(settings::get_i64(&hub.conn, "reminder_minute", 0) as f64);
    minute.connect_value_notify({
        let hub = hub.clone();
        move |row| {
            let _ = settings::set(&hub.conn, "reminder_minute", &(row.value() as i64).to_string());
        }
    });
    let goal_note = adw::SwitchRow::builder()
        .title("Tell me when I reach my goal")
        .active(settings::get_bool(&hub.conn, "notify_goal", true))
        .build();
    goal_note.connect_active_notify({
        let hub = hub.clone();
        move |row| {
            let _ = settings::set_bool(&hub.conn, "notify_goal", row.is_active());
        }
    });
    let test = adw::ActionRow::builder().title("Send a test notification").build();
    let test_button = gtk::Button::builder().label("Test").valign(gtk::Align::Center).build();
    test_button.connect_clicked({
        let app = app.clone();
        move |_| notify(&app, "test", "Molina", "Notifications work. Time to study!")
    });
    test.add_suffix(&test_button);

    let reminders = adw::PreferencesGroup::builder().title("Reminders and notifications").build();
    reminders.add(&remind);
    reminders.add(&hour);
    reminders.add(&minute);
    reminders.add(&goal_note);
    reminders.add(&test);
    page.add(&reminders);

    // --- Data ---
    let data = adw::ActionRow::builder()
        .title("Data folder")
        .subtitle(gtk::glib::markup_escape_text(&db::data_dir().to_string_lossy()))
        .subtitle_selectable(true)
        .build();
    let about = adw::PreferencesGroup::builder().title("Data").build();
    about.add(&data);
    page.add(&about);

    page.upcast()
}
