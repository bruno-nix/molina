//! help.rs - the Help page: what everything does, in plain words.

use super::setup;
use crate::{db, hub::Hub, icons};
use adw::prelude::*;
use gtk4 as gtk;
use libadwaita as adw;
use std::rc::Rc;

/// One card with an icon, a title and some text.
fn topic(icon: &str, title: &str, body: &str) -> gtk::Box {
    let card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).css_classes(vec!["molina-card"]).build();
    let head = gtk::Box::builder().spacing(8).build();
    head.append(&icons::image(icon, 20, "#2e9e62"));
    head.append(&gtk::Label::builder().label(title).css_classes(vec!["card-title"]).halign(gtk::Align::Start).build());
    card.append(&head);
    card.append(&gtk::Label::builder().label(body).wrap(true).xalign(0.0).halign(gtk::Align::Start).build());
    card
}

/// Builds the Help page.
pub fn build(hub: &Rc<Hub>, window: &adw::ApplicationWindow) -> gtk::Widget {
    let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).margin_top(20).margin_bottom(20).margin_start(16).margin_end(16).build();
    page.append(&gtk::Label::builder().label("Help").halign(gtk::Align::Start).css_classes(vec!["title-1"]).build());

    for (icon, title, body) in [
        ("play", "Start here", "1. In Library, press + and add something you study (choose a file, drag it in, or paste a link).\n2. Press Study, then Start. When you stop, type where you are and press Finish. Next time Molina shows that spot.\n3. In Practice, press New project, build it, push it, then press Review."),
        ("library", "Library", "Everything you study. Each row remembers where you stopped, how many proofs (screenshots or videos) you saved, and starts the study timer."),
        ("calendar", "Calendar", "Your plan. It shows your events, linked calendars, study sessions, practice projects and review results. Use Add event for your own tasks. In a small window it switches to day cards."),
        ("practice", "Practice and reviews", "Molina gives you a small project for the language you study. You build it in your practice repo (or local folder), then press Review. Molina checks the folder exists, the code uses what the brief asks for, the program runs, and the output matches. It cannot prove your code is perfect for every input."),
        ("progress", "Progress", "Charts of your study time and your daily goal."),
        ("reports", "Reports", "Topics you keep failing, how much code you typed vs pasted (from the VS Code extension), a map of any public GitHub repo, and Excel or PDF exports."),
        ("link", "Link Google or Outlook calendar", "Google Calendar: Settings > your calendar > Integrate calendar > copy the Secret address in iCal format.\nOutlook: Settings > Calendar > Shared calendars > Publish a calendar > copy the ICS link.\nThen paste it in Settings > Calendars. You can also import an .ics file."),
        ("shield", "Privacy and permissions", "Molina keeps everything on your computer. Notifications: reminders only. Files: only what you choose. Network: GitHub reviews and calendar links you add. Microphone and camera: never used."),
        ("bell", "Reminders", "Settings > Reminders. Pick a daily time. If you have not reached your goal by then, Molina sends one notification."),
    ] {
        page.append(&topic(icon, title, body));
    }

    // Buttons.
    let buttons = gtk::Box::builder().spacing(12).build();
    let again = gtk::Button::builder().label("Run setup again").css_classes(vec!["pill"]).build();
    again.connect_clicked({
        let (hub, window) = (hub.clone(), window.clone());
        move |_| setup::onboarding(&window, &hub)
    });
    let open_folder = gtk::Button::builder().label("Open data folder").css_classes(vec!["pill"]).build();
    open_folder.connect_clicked({
        let window = window.clone();
        move |_| {
            let file = gtk::gio::File::for_path(db::data_dir());
            gtk::FileLauncher::new(Some(&file)).launch(Some(&window), gtk::gio::Cancellable::NONE, |_| {});
        }
    });
    buttons.append(&again);
    buttons.append(&open_folder);
    page.append(&buttons);

    let clamp = adw::Clamp::builder().maximum_size(760).child(&page).build();
    gtk::ScrolledWindow::builder().child(&clamp).build().upcast()
}
