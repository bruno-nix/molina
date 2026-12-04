//! settings.rs - the Settings page, built from small groups.
//!
//! The same groups are reused by the first-run setup (setup.rs), so
//! everything you set up first can be changed here later.
//! Every change is saved right away in the database.

use crate::{aihub, calendar, db, hub::Hub, ics, icons, secrets, settings};
use super::ai_util;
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

/// How Molina looks and behaves: menu position, how books open.
pub fn behaviour_group(hub: &Rc<Hub>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title("Layout and reading").build();

    let menu = adw::ComboRow::builder().title("Menu position").subtitle("A bar at the top shows more content and is easier on a touch screen.").model(&gtk::StringList::new(&["Side bar on the left", "Bar at the top"])).build();
    menu.set_selected(if settings::get(&hub.conn, "nav_layout").ok().flatten().as_deref() == Some("top") { 1 } else { 0 });
    menu.connect_selected_notify({
        let hub = hub.clone();
        move |row| {
            let _ = settings::set(&hub.conn, "nav_layout", if row.selected() == 1 { "top" } else { "sidebar" });
            hub.changed();
        }
    });

    let open = adw::ComboRow::builder().title("When I open a book").subtitle("Molina's viewer saves your page by itself. PDFs and text files only; websites open in your browser.").model(&gtk::StringList::new(&["Ask me every time", "Use Molina's viewer", "Use another app"])).build();
    open.set_selected(match settings::get(&hub.conn, "open_mode").ok().flatten().as_deref() { Some("internal") => 1, Some("external") => 2, _ => 0 });
    open.connect_selected_notify({
        let hub = hub.clone();
        move |row| {
            let _ = settings::set(&hub.conn, "open_mode", ["ask", "internal", "external"][row.selected().min(2) as usize]);
        }
    });
    group.add(&menu);
    group.add(&open);
    group
}

/// AI providers: paste a key, see what is left, add your own provider.
pub fn ai_group(hub: &Rc<Hub>, window: &adw::ApplicationWindow) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("AI providers")
        .description(
            "Free AI services that run on their servers (not on your laptop). Paste a free key for any you like. \
             Keys are stored in your system keyring (or a private file) and never leave your computer except to the provider you choose. \
             Free tiers have daily limits that change; Molina shows an estimate and continues with the next AI when one runs out.",
        )
        .build();
    let subtitles: Rc<RefCell<Vec<(adw::ExpanderRow, String)>>> = Rc::new(RefCell::new(Vec::new()));

    for p in aihub::providers(&hub.conn) {
        let row = adw::ExpanderRow::builder().title(glib::markup_escape_text(&p.name)).build();
        subtitles.borrow_mut().push((row.clone(), p.id.clone()));

        let note = adw::ActionRow::builder().title("About").subtitle(glib::markup_escape_text(&p.note)).subtitle_lines(0).build();
        row.add_row(&note);

        let key = adw::PasswordEntryRow::builder().title("API key (paste it and press the tick)").show_apply_button(true).build();
        key.connect_apply({
            let (hub, id) = (hub.clone(), p.id.clone());
            move |entry| {
                let text = entry.text().trim().to_string();
                if text.is_empty() {
                    return;
                }
                match secrets::store(&secrets::base_dir(), &id, &text, true) {
                    Ok(_) => {
                        entry.set_text(""); // do not keep the key on screen
                        hub.changed();
                    }
                    Err(e) => entry.set_title(&format!("Could not save: {e}")),
                }
            }
        });
        row.add_row(&key);

        let tools = adw::ActionRow::builder().title("Key").build();
        if !p.signup.is_empty() {
            let get = gtk::Button::builder().label("Get a free key").valign(gtk::Align::Center).build();
            get.connect_clicked({
                let (window, url) = (window.clone(), p.signup.clone());
                move |_| gtk::UriLauncher::new(&url).launch(Some(&window), gio::Cancellable::NONE, |_| {})
            });
            tools.add_suffix(&get);
        }
        let remove = gtk::Button::builder().label("Remove key").valign(gtk::Align::Center).css_classes(vec!["destructive-action".to_string()]).build();
        remove.connect_clicked({
            let (hub, id, custom) = (hub.clone(), p.id.clone(), p.custom);
            move |_| {
                secrets::delete(&secrets::base_dir(), &id, true);
                if custom {
                    let _ = aihub::remove_custom(&hub.conn, &id);
                }
                hub.changed();
            }
        });
        tools.add_suffix(&remove);
        row.add_row(&tools);
        group.add(&row);
    }

    // Subtitles show the key state and what is left today.
    let refresh: Rc<dyn Fn()> = {
        let (hub, subtitles) = (hub.clone(), subtitles.clone());
        Rc::new(move || {
            for p in aihub::providers(&hub.conn) {
                if let Some((row, _)) = subtitles.borrow().iter().find(|(_, id)| *id == p.id) {
                    let state = if ai_util::has_key(&p.id) { "Key saved" } else { "No key yet" };
                    row.set_subtitle(&glib::markup_escape_text(&format!("{state} · {}", aihub::usage_label(&hub.conn, &p))));
                }
            }
        })
    };
    refresh();
    hub.listen({
        let refresh = refresh.clone();
        move || refresh()
    });

    // Add your own provider (any OpenAI-compatible address).
    let name = adw::EntryRow::builder().title("Your provider: name").build();
    let url = adw::EntryRow::builder().title("Address, for example https://api.example.com/v1").build();
    let model = adw::EntryRow::builder().title("Model name").build();
    let key = adw::PasswordEntryRow::builder().title("API key").build();
    let unlimited = adw::SwitchRow::builder().title("This one has no usage limit").subtitle("Shows the ∞ Unlimited badge. Only turn it on if that is true (for example your own server).").build();
    let add = gtk::Button::builder().label("Add provider").halign(gtk::Align::Start).css_classes(vec!["pill".to_string()]).build();
    let status = gtk::Label::builder().halign(gtk::Align::Start).wrap(true).css_classes(vec!["dim-label".to_string()]).build();
    add.connect_clicked({
        let (hub, name, url, model, key, unlimited, status) = (hub.clone(), name.clone(), url.clone(), model.clone(), key.clone(), unlimited.clone(), status.clone());
        move |_| {
            match aihub::add_custom(&hub.conn, name.text().trim(), url.text().trim(), model.text().trim(), unlimited.is_active(), None) {
                Ok(()) => {
                    let id: String = name.text().to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
                    if !key.text().trim().is_empty() {
                        let _ = secrets::store(&secrets::base_dir(), &format!("custom-{id}"), key.text().trim(), true);
                    }
                    for e in [&name, &url, &model] {
                        e.set_text("");
                    }
                    key.set_text("");
                    status.set_label("Added. Restart Molina to see it in the list above; it is already usable in Chat.");
                    hub.changed();
                }
                Err(e) => status.set_label(&e),
            }
        }
    });
    let extra = adw::ExpanderRow::builder().title("Add your own provider").subtitle("Any service that uses the OpenAI format").build();
    for w in [name.upcast_ref::<gtk::Widget>(), url.upcast_ref(), model.upcast_ref(), key.upcast_ref(), unlimited.upcast_ref()] {
        extra.add_row(w);
    }
    let add_row = adw::ActionRow::builder().build();
    add_row.add_suffix(&add);
    extra.add_row(&add_row);
    extra.add_row(&adw::ActionRow::builder().child(&status).build());
    group.add(&extra);

    // Fallback order.
    let order = setting_entry(hub, "Order to try when one runs out (provider ids, e.g. groq,cerebras,google)", "ai_fallback", settings::get(&hub.conn, "ai_fallback").ok().flatten().unwrap_or_default());
    group.add(&order);
    group
}

/// Builds the Settings page.
pub fn build(hub: &Rc<Hub>, app: &adw::Application, window: &adw::ApplicationWindow) -> gtk::Widget {
    let page = adw::PreferencesPage::new();
    page.add(&behaviour_group(hub));
    page.add(&ai_group(hub, window));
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
