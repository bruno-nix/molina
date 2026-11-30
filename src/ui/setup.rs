//! setup.rs - first-run setup.
//!
//! Molina is for many people, so nothing is decided for you. On first run:
//!   1. `location_window` asks where to keep your data (before anything is created).
//!   2. `onboarding` is a short guide: your practice repo, goal and reminders,
//!      what Molina uses (permissions), and an optional calendar link.
//! You can run the guide again from Help, and every answer lives in Settings.

use super::settings as groups;
use crate::{config, hub::Hub, settings};
use adw::prelude::*;
use gtk4 as gtk;
use gtk::gio;
use libadwaita as adw;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

/// A page of the guide: a big title, an explanation and the content.
fn step(title: &str, text: &str, content: &impl IsA<gtk::Widget>) -> gtk::Widget {
    let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(14).margin_top(18).margin_bottom(12).margin_start(24).margin_end(24).build();
    page.append(&gtk::Label::builder().label(title).halign(gtk::Align::Start).css_classes(vec!["title-1"]).wrap(true).build());
    page.append(&gtk::Label::builder().label(text).halign(gtk::Align::Start).xalign(0.0).wrap(true).css_classes(vec!["dim-label"]).build());
    page.append(content);
    gtk::ScrolledWindow::builder().child(&page).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build().upcast()
}

/// The Molina logo.
fn logo(size: i32) -> gtk::Image {
    let bytes = gtk::glib::Bytes::from_static(include_bytes!("../../data/icons/molina-256.png"));
    match gtk::gdk::Texture::from_bytes(&bytes) {
        Ok(texture) => {
            let image = gtk::Image::from_paintable(Some(&texture));
            image.set_pixel_size(size);
            image
        }
        Err(_) => gtk::Image::new(),
    }
}

/// Step 0 of the very first run: where should Molina keep its data?
/// `done` is called when you press Continue.
pub fn location_window(app: &adw::Application, done: Rc<dyn Fn()>) {
    super::theme::load();
    let window = adw::ApplicationWindow::builder().application(app).title("Welcome to Molina").default_width(560).default_height(640).build();

    let chosen: Rc<RefCell<PathBuf>> = Rc::new(RefCell::new(PathBuf::new()));
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(vec!["boxed-list"]).build();

    // The suggestions are radio buttons (check buttons in one group).
    // The first check button leads the group; the others join it.
    let leader = gtk::CheckButton::new();
    for (i, (label, why, path)) in config::suggestions().into_iter().enumerate() {
        let row = adw::ActionRow::builder().title(label).subtitle(format!("{why}\n{}", path.display())).activatable(true).build();
        let check = if i == 0 { leader.clone() } else { gtk::CheckButton::new() };
        if i == 0 {
            check.set_active(true);
            *chosen.borrow_mut() = path.clone();
        } else {
            check.set_group(Some(&leader));
        }
        row.add_prefix(&check);
        row.set_activatable_widget(Some(&check));
        check.connect_toggled({
            let chosen = chosen.clone();
            move |c| {
                if c.is_active() {
                    *chosen.borrow_mut() = path.clone();
                }
            }
        });
        list.append(&row);
    }

    // "Choose another folder".
    let other = adw::ActionRow::builder().title("Another folder").subtitle("Pick any folder you like.").build();
    let other_check = gtk::CheckButton::new();
    other_check.set_group(Some(&leader));
    other.add_prefix(&other_check);
    let browse = gtk::Button::builder().label("Browse").valign(gtk::Align::Center).build();
    other.add_suffix(&browse);
    browse.connect_clicked({
        let (window, chosen, other, other_check) = (window.clone(), chosen.clone(), other.clone(), other_check.clone());
        move |_| {
            let chooser = gtk::FileDialog::builder().title("Choose a data folder").build();
            let (chosen, other, other_check) = (chosen.clone(), other.clone(), other_check.clone());
            chooser.select_folder(Some(&window), gio::Cancellable::NONE, move |result| {
                if let Some(path) = result.ok().and_then(|f| f.path()) {
                    other.set_subtitle(&path.to_string_lossy());
                    *chosen.borrow_mut() = path;
                    other_check.set_active(true);
                }
            });
        }
    });
    list.append(&other);

    let go = gtk::Button::builder().label("Continue").halign(gtk::Align::Center).css_classes(vec!["suggested-action", "pill"]).build();
    let message = gtk::Label::builder().css_classes(vec!["error"]).wrap(true).build();

    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(16).margin_top(24).margin_bottom(24).margin_start(24).margin_end(24).build();
    content.append(&logo(96));
    content.append(&gtk::Label::builder().label("Welcome to Molina").css_classes(vec!["title-1"]).build());
    content.append(&gtk::Label::builder().label("First, choose where Molina keeps your data: your database, proof screenshots and reports. Nothing leaves your computer.").wrap(true).justify(gtk::Justification::Center).css_classes(vec!["dim-label"]).build());
    content.append(&list);
    content.append(&message);
    content.append(&go);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&gtk::ScrolledWindow::builder().child(&adw::Clamp::builder().maximum_size(520).child(&content).build()).build()));
    window.set_content(Some(&toolbar));

    go.connect_clicked({
        let (window, chosen) = (window.clone(), chosen.clone());
        move |_| {
            let dir = chosen.borrow().clone();
            if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| config::save_data_dir(&dir)) {
                message.set_label(&format!("Could not use that folder: {e}"));
                return;
            }
            window.close();
            done();
        }
    });
    window.present();
}

/// The guided setup dialog.
pub fn onboarding(window: &adw::ApplicationWindow, hub: &Rc<Hub>) {
    let app = window.application().and_then(|a| a.downcast::<adw::Application>().ok());
    let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::SlideLeftRight).vexpand(true).build();

    // 1. Welcome.
    let welcome = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).halign(gtk::Align::Center).build();
    welcome.append(&logo(120));
    welcome.append(&gtk::Label::builder().label("Molina keeps track of what you study, gives you practice projects, reviews them, and keeps your streak.").wrap(true).justify(gtk::Justification::Center).build());
    stack.add_named(&step("Let's set things up", "A few quick questions. You can change every answer later in Settings.", &welcome), Some("welcome"));

    // 2. Practice repo.
    stack.add_named(
        &step(
            "Where will you keep your practice projects?",
            "Molina gives you small projects. You build them in a GitHub repo that YOU create (public), or in a folder on your computer. Molina then reviews them. Leave this empty for now if you are not ready.",
            &groups::practice_group(hub, window),
        ),
        Some("practice"),
    );

    // 3. Goal and reminders.
    let goals = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(14).build();
    goals.append(&groups::goal_group(hub));
    if let Some(app) = &app {
        goals.append(&groups::reminder_group(hub, app));
    }
    stack.add_named(&step("Your goal and reminders", "How many minutes a day do you want to study? Molina can remind you with a notification.", &goals), Some("goal"));

    // 4. What Molina uses.
    let perms = adw::PreferencesGroup::new();
    for (title, text) in [
        ("Notifications", "Used for reminders and goal messages. Your system may ask you to allow them."),
        ("Files and folders", "Only the files and folders you choose (your data folder, books, proofs, practice folder)."),
        ("Network", "Only to download your public GitHub repo for reviews and the calendar links you add."),
        ("Microphone and camera", "Not used. Molina never records you."),
    ] {
        perms.add(&adw::ActionRow::builder().title(title).subtitle(text).build());
    }
    stack.add_named(&step("What Molina uses", "Molina asks for as little as possible.", &perms), Some("perms"));

    // 5. Calendar.
    stack.add_named(&step("Link a calendar (optional)", "See your classes and events next to your study plan. Paste the ICS link of your Google or Outlook calendar. The Help page shows where to find it.", &groups::calendar_group(hub, window)), Some("calendar"));

    // 6. Done.
    let done = gtk::Box::builder().orientation(gtk::Orientation::Vertical).halign(gtk::Align::Center).build();
    done.append(&logo(120));
    stack.add_named(&step("You are ready", "Add something you study in the Library and press Study. Press Help any time you are unsure.", &done), Some("done"));

    let order = ["welcome", "practice", "goal", "perms", "calendar", "done"];
    let index = Rc::new(Cell::new(0usize));

    let back = gtk::Button::builder().label("Back").css_classes(vec!["pill"]).visible(false).build();
    let skip = gtk::Button::builder().label("Skip setup").css_classes(vec!["flat"]).build();
    let next = gtk::Button::builder().label("Next").css_classes(vec!["suggested-action", "pill"]).build();
    let bar = gtk::Box::builder().spacing(10).margin_top(8).margin_bottom(14).margin_start(18).margin_end(18).build();
    bar.append(&skip);
    bar.append(&gtk::Box::builder().hexpand(true).build());
    bar.append(&back);
    bar.append(&next);

    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
    content.append(&stack);
    content.append(&bar);
    let dialog = adw::Dialog::builder().title("Setup").content_width(600).content_height(620).child(&content).build();

    let show = {
        let (stack, back, next, index) = (stack.clone(), back.clone(), next.clone(), index.clone());
        move || {
            stack.set_visible_child_name(order[index.get()]);
            back.set_visible(index.get() > 0);
            next.set_label(if index.get() == order.len() - 1 { "Finish" } else { "Next" });
        }
    };
    next.connect_clicked({
        let (dialog, hub, index, show) = (dialog.clone(), hub.clone(), index.clone(), show.clone());
        move |_| {
            if index.get() == order.len() - 1 {
                let _ = settings::set_bool(&hub.conn, "onboarded", true);
                hub.changed();
                dialog.close();
            } else {
                index.set(index.get() + 1);
                show();
            }
        }
    });
    back.connect_clicked({
        let (index, show) = (index.clone(), show.clone());
        move |_| {
            index.set(index.get().saturating_sub(1));
            show();
        }
    });
    skip.connect_clicked({
        let (dialog, hub) = (dialog.clone(), hub.clone());
        move |_| {
            let _ = settings::set_bool(&hub.conn, "onboarded", true);
            dialog.close();
        }
    });

    show();
    dialog.present(window);
}
