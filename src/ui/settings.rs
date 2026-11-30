//! settings.rs - the Settings page, built from small groups.
//!
//! The same groups are reused by the first-run setup (setup.rs), so
//! everything you set up first can be changed here later.
//! Every change is saved right away in the database.

use crate::{calendar, db, hub::Hub, ics, icons, settings};
use adw::prelude::*;
use gtk4 as gtk;
use gtk::{gio, glib};
use libadwaita as adw;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

/// Sends a desktop notification.
pub fn notify(app: &adw::Application, id: &str, title: &str, body: &str) {
    let notification = gio::Notification::new(title);
    notification.set_body(Some(body));
    app.send_notification(Some(id), &notification);
}

/// An entry row that saves its text into a setting as you type.
fn setting_entry(hub: &Rc<Hub>, title: &str, key: &'static str, value: String) -> adw::EntryRow {
    let row = adw::EntryRow::builder().title(title).text(value).build();
    row.connect_changed({
        let hub = hub.clone();
        move |r| {
            let _ = settings::set(&hub.conn, key, r.text().trim());
        }
    });
    row
}

/// GitHub username, practice repo and optional local folder.
pub fn practice_group(hub: &Rc<Hub>, window: &adw::ApplicationWindow) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Practice projects")
        .description(
            "Molina reviews the projects you build. Put them in a GitHub repo you create yourself (public), \
             or in a folder on your computer. Each project goes in its own folder inside.",
        )
        .build();

    group.add(&setting_entry(hub, "Your GitHub username", "github_user", settings::github_user(&hub.conn)));
    group.add(&setting_entry(hub, "Practice repo name on GitHub", "practice_repo", settings::practice_repo(&hub.conn)));

    // Optional local folder (leave empty to use GitHub).
    let local = setting_entry(hub, "Local folder instead of GitHub (optional)", "practice_local", settings::practice_local(&hub.conn).unwrap_or_default());
    let browse = gtk::Button::builder().icon_name("folder-open-symbolic").tooltip_text("Choose a folder").valign(gtk::Align::Center).css_classes(vec!["flat"]).build();
    browse.connect_clicked({
        let (window, local) = (window.clone(), local.clone());
        move |_| {
            let chooser = gtk::FileDialog::builder().title("Choose your practice folder").build();
            let local = local.clone();
            chooser.select_folder(Some(&window), gio::Cancellable::NONE, move |result| {
                if let Some(path) = result.ok().and_then(|f| f.path()) {
                    local.set_text(&path.to_string_lossy());
                }
            });
        }
    });
    local.add_suffix(&browse);
    group.add(&local);
    group
}

/// Daily goal.
pub fn goal_group(hub: &Rc<Hub>) -> adw::PreferencesGroup {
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
    let group = adw::PreferencesGroup::builder().title("Goal").build();
    group.add(&goal);
    group
}

/// Reminders and notifications.
pub fn reminder_group(hub: &Rc<Hub>, app: &adw::Application) -> adw::PreferencesGroup {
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
    let goal_note = adw::SwitchRow::builder().title("Tell me when I reach my goal").active(settings::get_bool(&hub.conn, "notify_goal", true)).build();
    goal_note.connect_active_notify({
        let hub = hub.clone();
        move |row| {
            let _ = settings::set_bool(&hub.conn, "notify_goal", row.is_active());
        }
    });
    let test = adw::ActionRow::builder().title("Send a test notification").subtitle("Your system may ask you to allow notifications.").build();
    let test_button = gtk::Button::builder().label("Test").valign(gtk::Align::Center).build();
    test_button.connect_clicked({
        let app = app.clone();
        move |_| notify(&app, "test", "Molina", "Notifications work. Time to study!")
    });
    test.add_suffix(&test_button);

    let group = adw::PreferencesGroup::builder().title("Reminders and notifications").build();
    for row in [remind.upcast_ref::<gtk::Widget>(), hour.upcast_ref(), minute.upcast_ref(), goal_note.upcast_ref(), test.upcast_ref()] {
        group.add(row);
    }
    group
}

/// Downloads a linked calendar in the background and saves its events.
pub fn sync_calendar(hub: &Rc<Hub>, id: i64, url: String, status: Option<gtk::Label>) {
    let hub = hub.clone();
    if let Some(s) = &status {
        s.set_label("Syncing...");
    }
    glib::spawn_future_local(async move {
        let result = gio::spawn_blocking(move || calendar::fetch(&url)).await;
        let message = match result {
            Ok(Ok(text)) => match calendar::replace_calendar_events(&hub.conn, id, &ics::parse(&text)) {
                Ok(n) => format!("Synced {n} events."),
                Err(e) => format!("Could not save events: {e}"),
            },
            Ok(Err(e)) => e,
            Err(_) => "Something went wrong.".to_string(),
        };
        if let Some(s) = status {
            s.set_label(&message);
        }
        hub.changed();
    });
}

/// Syncs every linked calendar that has a link (used at start and every 30 minutes).
pub fn sync_all(hub: &Rc<Hub>) {
    for cal in calendar::calendars(&hub.conn).unwrap_or_default() {
        if !cal.url.is_empty() {
            sync_calendar(hub, cal.id, cal.url, None);
        }
    }
}

/// Link Google/Outlook calendars (by ICS link) or import a file.
pub fn calendar_group(hub: &Rc<Hub>, window: &adw::ApplicationWindow) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Calendars")
        .description("Paste the ICS link of your Google or Outlook calendar (see Help), or import an .ics file. Linked calendars refresh every 30 minutes.")
        .build();

    let name = adw::EntryRow::builder().title("Name (for example School)").build();
    let link = adw::EntryRow::builder().title("ICS link (https:// or webcal://)").build();
    let status = gtk::Label::builder().halign(gtk::Align::Start).wrap(true).css_classes(vec!["dim-label"]).build();

    let add = gtk::Button::builder().label("Add and sync").css_classes(vec!["suggested-action", "pill"]).build();
    let import = gtk::Button::builder().label("Import .ics file").css_classes(vec!["pill"]).build();
    let buttons = gtk::Box::builder().spacing(10).margin_top(6).build();
    buttons.append(&add);
    buttons.append(&import);

    // Rows for the calendars you already linked (rebuilt when data changes).
    let rows: Rc<RefCell<Vec<gtk::Widget>>> = Rc::new(RefCell::new(Vec::new()));
    let fill: Rc<dyn Fn()> = {
        let (hub, group, rows, status) = (hub.clone(), group.clone(), rows.clone(), status.clone());
        Rc::new(move || {
            for old in rows.borrow_mut().drain(..) {
                group.remove(&old);
            }
            for cal in calendar::calendars(&hub.conn).unwrap_or_default() {
                let subtitle = format!("{} events · {}", cal.events, cal.last_sync.clone().unwrap_or_else(|| "never synced".to_string()));
                let row = adw::ActionRow::builder().title(glib::markup_escape_text(&cal.name)).subtitle(subtitle).build();
                if !cal.url.is_empty() {
                    let sync = gtk::Button::builder().tooltip_text("Sync now").valign(gtk::Align::Center).css_classes(vec!["flat", "circular"]).build();
                    sync.set_child(Some(&icons::image("refresh", 16, "#2e9e62")));
                    sync.connect_clicked({
                        let (hub, status, url, id) = (hub.clone(), status.clone(), cal.url.clone(), cal.id);
                        move |_| sync_calendar(&hub, id, url.clone(), Some(status.clone()))
                    });
                    row.add_suffix(&sync);
                }
                let remove = gtk::Button::builder().tooltip_text("Remove").valign(gtk::Align::Center).css_classes(vec!["flat", "circular"]).build();
                remove.set_child(Some(&icons::image("trash", 16, "#c0392b")));
                remove.connect_clicked({
                    let (hub, id) = (hub.clone(), cal.id);
                    move |_| {
                        let _ = calendar::remove_calendar(&hub.conn, id);
                        hub.changed();
                    }
                });
                row.add_suffix(&remove);
                group.add(&row);
                rows.borrow_mut().push(row.upcast());
            }
        })
    };
    group.add(&name);
    group.add(&link);
    fill();
    hub.listen({
        let fill = fill.clone();
        move || fill()
    });

    add.connect_clicked({
        let (hub, name, link, status) = (hub.clone(), name.clone(), link.clone(), status.clone());
        move |_| {
            let url = link.text().trim().to_string();
            if url.is_empty() {
                status.set_label("Paste an ICS link first.");
                return;
            }
            let title = if name.text().trim().is_empty() { "My calendar".to_string() } else { name.text().trim().to_string() };
            if let Ok(id) = calendar::add_calendar(&hub.conn, &title, &url) {
                name.set_text("");
                link.set_text("");
                hub.changed();
                sync_calendar(&hub, id, url, Some(status.clone()));
            }
        }
    });
    import.connect_clicked({
        let (hub, window, status) = (hub.clone(), window.clone(), status.clone());
        move |_| {
            let filter = gtk::FileFilter::new();
            filter.set_name(Some("Calendar files (.ics)"));
            filter.add_pattern("*.ics");
            let filters = gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            let chooser = gtk::FileDialog::builder().title("Choose an .ics file").filters(&filters).build();
            let (hub, status) = (hub.clone(), status.clone());
            chooser.open(Some(&window), gio::Cancellable::NONE, move |result| {
                let Some(path) = result.ok().and_then(|f| f.path()) else { return };
                let Ok(text) = std::fs::read_to_string(&path) else {
                    status.set_label("Could not read that file.");
                    return;
                };
                let title = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Imported calendar").to_string();
                if let Ok(id) = calendar::add_calendar(&hub.conn, &title, "") {
                    match calendar::replace_calendar_events(&hub.conn, id, &ics::parse(&text)) {
                        Ok(n) => status.set_label(&format!("Imported {n} events.")),
                        Err(e) => status.set_label(&format!("Could not import: {e}")),
                    }
                    hub.changed();
                }
            });
        }
    });

    // The buttons and status sit under the list, inside the group.
    let extra = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
    extra.append(&buttons);
    extra.append(&status);
    group.add(&extra);
    group
}

/// Builds the Settings page.
pub fn build(hub: &Rc<Hub>, app: &adw::Application, window: &adw::ApplicationWindow) -> gtk::Widget {
    let page = adw::PreferencesPage::new();
    page.add(&practice_group(hub, window));
    page.add(&goal_group(hub));
    page.add(&reminder_group(hub, app));
    page.add(&calendar_group(hub, window));

    // Where the data lives.
    let data = adw::ActionRow::builder()
        .title("Data folder")
        .subtitle(glib::markup_escape_text(&db::data_dir().to_string_lossy()))
        .subtitle_selectable(true)
        .build();
    let open = gtk::Button::builder().label("Open").valign(gtk::Align::Center).build();
    open.connect_clicked({
        let window = window.clone();
        move |_| {
            let file = gio::File::for_path(PathBuf::from(db::data_dir()));
            gtk::FileLauncher::new(Some(&file)).launch(Some(&window), gio::Cancellable::NONE, |_| {});
        }
    });
    data.add_suffix(&open);
    let note = adw::ActionRow::builder()
        .title("Change the data folder")
        .subtitle("Close Molina, move the folder, then edit data_dir in ~/.config/molina/config.")
        .build();
    let group = adw::PreferencesGroup::builder().title("Data").build();
    group.add(&data);
    group.add(&note);
    page.add(&group);

    page.upcast()
}
