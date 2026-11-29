//! practice.rs - the Practice tab: projects to build and push to GitHub.
//!
//! "New project" makes an assignment from what you are studying.
//! After you push your work, "Review" downloads your repo and checks it.
//! Reviews run in the background so the window never freezes.

use crate::{assignments, hub::Hub, inbox, reviewer, settings, sources};
use std::path::PathBuf;
use adw::prelude::*;
use gtk4 as gtk;
use gtk::{gio, glib};
use libadwaita as adw;
use std::rc::Rc;

/// Builds the Practice page.
pub fn build(hub: &Rc<Hub>) -> gtk::Widget {
    // --- Practice repo (your GitHub username is in Settings) ---
    let repo = adw::ActionRow::builder()
        .title("Practice repo")
        .subtitle(format!(
            "Every project goes in its own folder inside your repo `{}`. Change the repo, your GitHub username or a local folder in Settings.",
            settings::practice_repo(&hub.conn)
        ))
        .build();
    let group = adw::PreferencesGroup::builder().title("GitHub").build();
    group.add(&repo);

    // --- New project button ---
    let new_button = gtk::Button::builder()
        .label("New project")
        .halign(gtk::Align::Start)
        .css_classes(vec!["suggested-action", "pill"])
        .build();
    let status = gtk::Label::builder().halign(gtk::Align::Start).css_classes(vec!["dim-label"]).build();

    // --- List of projects ---
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(vec!["boxed-list"])
        .build();

    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(12)
        .margin_end(12)
        .build();
    for w in [
        group.upcast_ref::<gtk::Widget>(),
        new_button.upcast_ref(),
        status.upcast_ref(),
        list.upcast_ref(),
    ] {
        page.append(w);
    }
    let clamp = adw::Clamp::builder().maximum_size(640).child(&page).build();
    let scroller = gtk::ScrolledWindow::builder().child(&clamp).build();

    new_button.connect_clicked({
        let (hub, status) = (hub.clone(), status.clone());
        move |_| match sources::most_recent(&hub.conn) {
            Ok(Some(source_id)) => {
                status.set_label("");
                let _ = assignments::generate(&hub.conn, source_id);
                hub.changed();
            }
            _ => status.set_label("Add a study source in the Library first."),
        }
    });

    hub.listen({
        let (hub, list) = (hub.clone(), list.clone());
        move || refresh(&hub, &list)
    });
    refresh(hub, &list);

    scroller.upcast()
}

/// Rebuilds the list of projects.
fn refresh(hub: &Rc<Hub>, list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }

    for a in assignments::list(&hub.conn).unwrap_or_default() {
        let status = match a.last_passed {
            Some(true) => "Passed",
            Some(false) => "Needs work",
            None => "Not reviewed",
        };
        let expander = adw::ExpanderRow::builder()
            .title(glib::markup_escape_text(&a.title))
            .subtitle(format!("{} · {}", a.topic, status))
            .build();

        // What to build.
        expander.add_row(
            &adw::ActionRow::builder()
                .title("Brief")
                .subtitle(glib::markup_escape_text(&a.brief))
                .subtitle_lines(0)
                .build(),
        );

        // The latest review result.
        if let Some(notes) = assignments::last_notes(&hub.conn, a.id) {
            expander.add_row(
                &adw::ActionRow::builder()
                    .title("Last review")
                    .subtitle(glib::markup_escape_text(&notes))
                    .subtitle_lines(0)
                    .build(),
            );
        }

        // Review button.
        let review_row = adw::ActionRow::builder()
            .title("Review my work")
            .subtitle("Push to GitHub first, then press Review.")
            .build();
        let review_button = gtk::Button::builder()
            .label("Review")
            .valign(gtk::Align::Center)
            .css_classes(vec!["suggested-action"])
            .build();
        review_button.connect_clicked({
            let (hub, a) = (hub.clone(), a.clone());
            move |button| start_review(&hub, &a, button)
        });
        review_row.add_suffix(&review_button);
        expander.add_row(&review_row);

        list.append(&expander);
    }
}

/// Runs a review in the background and saves the result.
fn start_review(hub: &Rc<Hub>, a: &assignments::Assignment, button: &gtk::Button) {
    button.set_sensitive(false);
    button.set_label("Reviewing…");

    // Read what we need from the database NOW (on the main thread),
    // because the database connection cannot move to another thread.
    let target = match settings::practice_local(&hub.conn) {
        Some(dir) => reviewer::Target::Local(PathBuf::from(dir)),
        None => reviewer::Target::GitHub { user: settings::github_user(&hub.conn), repo: settings::practice_repo(&hub.conn) },
    };
    let flagged = inbox::flagged_lines_in(&hub.conn, &a.folder).unwrap_or(0);
    let id = a.id;
    let for_thread = a.clone();
    let hub = hub.clone();

    glib::spawn_future_local(async move {
        // spawn_blocking runs the slow work (git + running code) in a helper thread.
        if let Ok(outcome) = gio::spawn_blocking(move || reviewer::review(&target, &for_thread, flagged)).await {
            let _ = assignments::record_review(&hub.conn, id, outcome.passed, &outcome.notes);
        }
        hub.changed();
    });
}
