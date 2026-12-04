//! study.rs - the dialog you open when you sit down to study.
//!
//! You press Start, a timer runs, and when you press Finish Molina saves
//! where you stopped. If you close the dialog while the timer is running,
//! the session is still saved, so you never lose study time.

use crate::{hub::Hub, progress, proofs, sessions, settings, sources::Source};
use adw::prelude::*;
use gtk4 as gtk;
use gtk::{gio, glib};
use libadwaita as adw;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

/// Shows the study dialog for one source.
pub fn show(hub: &Rc<Hub>, window: &adw::ApplicationWindow, source: &Source) {
    let source_id = source.id;

    // Where you stopped last time (empty if never).
    let last = progress::get_position(&hub.conn, source_id).ok().flatten().unwrap_or_default();

    let position = adw::EntryRow::builder().title("Where I am now").text(last).build();
    let group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(&source.title))
        .description("Update this when you finish, so Molina knows where you stopped.")
        .build();
    group.add(&position);

    // Big timer text.
    let timer = gtk::Label::builder().label("00:00").css_classes(vec!["title-1"]).build();

    let start = gtk::Button::builder()
        .label("Start")
        .halign(gtk::Align::Center)
        .css_classes(vec!["suggested-action", "pill"])
        .build();
    let cancel = gtk::Button::builder()
        .label("Cancel")
        .halign(gtk::Align::Center)
        .css_classes(vec!["destructive-action", "pill"])
        .build();
    let start_row = gtk::Box::builder().spacing(12).halign(gtk::Align::Center).build();
    // "Open and start" opens the book or website and starts the timer in one click.
    let open_start = gtk::Button::builder().label("Open and start").css_classes(vec!["suggested-action", "pill"]).build();
    start.set_label("Timer only");
    start.remove_css_class("suggested-action");
    start_row.append(&cancel);
    start_row.append(&start);
    start_row.append(&open_start);
    let finish = gtk::Button::builder()
        .label("Finish")
        .halign(gtk::Align::Center)
        .css_classes(vec!["pill"])
        .visible(false)
        .build();

    // Proof (screenshot or video) button and its status text.
    let proof_button = gtk::Button::builder()
        .label("Add screenshot or video proof")
        .halign(gtk::Align::Center)
        .build();
    let proof_label = gtk::Label::builder()
        .label(proof_text(hub, source_id))
        .css_classes(vec!["dim-label"])
        .build();

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(12)
        .margin_bottom(18)
        .margin_start(18)
        .margin_end(18)
        .build();
    for w in [
        group.upcast_ref::<gtk::Widget>(),
        timer.upcast_ref(),
        start_row.upcast_ref(),
        finish.upcast_ref(),
        proof_button.upcast_ref(),
        proof_label.upcast_ref(),
    ] {
        content.append(w);
    }

    let dialog_cell: Rc<RefCell<Option<adw::Dialog>>> = Rc::new(RefCell::new(None));
    let dialog = adw::Dialog::builder()
        .title("Study")
        .content_width(440)
        .child(&content)
        .build();

    *dialog_cell.borrow_mut() = Some(dialog.clone());

    // The id of the running session (None = not running).
    let session: Rc<Cell<Option<i64>>> = Rc::new(Cell::new(None));
    let started_at: Rc<RefCell<Option<Instant>>> = Rc::new(RefCell::new(None));

    // --- Start ---
    {
        let (hub, session, started_at, timer) = (hub.clone(), session.clone(), started_at.clone(), timer.clone());
        let (start_btn, finish_btn) = (start_row.clone(), finish.clone());
        start.connect_clicked(move |_| {
            if let Ok(id) = sessions::start(&hub.conn, source_id) {
                session.set(Some(id));
                *started_at.borrow_mut() = Some(Instant::now());
                start_btn.set_visible(false);
                finish_btn.set_visible(true);

                // Update the timer label every second while the session runs.
                let (session, started_at, timer) = (session.clone(), started_at.clone(), timer.clone());
                glib::timeout_add_seconds_local(1, move || {
                    if session.get().is_none() {
                        return glib::ControlFlow::Break;
                    }
                    if let Some(t) = *started_at.borrow() {
                        let secs = t.elapsed().as_secs();
                        timer.set_label(&format!("{:02}:{:02}", secs / 60, secs % 60));
                    }
                    glib::ControlFlow::Continue
                });
            }
        });
    }

    // --- Open the source (in Molina's viewer or another app), then start the timer ---
    open_start.connect_clicked({
        let (hub, window, start, source, dialog_cell) = (hub.clone(), window.clone(), start.clone(), source.clone(), dialog_cell.clone());
        move |_| {
            let is_link = source.location.starts_with("http://") || source.location.starts_with("https://");
            let can_view = !is_link && super::viewer::supports(&source.location);
            let mode = settings::get(&hub.conn, "open_mode").ok().flatten().unwrap_or_else(|| "ask".to_string());
            let open_external = {
                let (window, location) = (window.clone(), source.location.clone());
                move || {
                    if location.starts_with("http://") || location.starts_with("https://") {
                        gtk::UriLauncher::new(&location).launch(Some(&window), gio::Cancellable::NONE, |_| {});
                    } else if std::path::Path::new(&location).exists() {
                        gtk::FileLauncher::new(Some(&gio::File::for_path(&location))).launch(Some(&window), gio::Cancellable::NONE, |_| {});
                    }
                }
            };
            // Websites open in your browser for now (an in-app web viewer is planned).
            if !can_view || mode == "external" {
                open_external();
                start.emit_clicked();
                return;
            }
            let open_internal = {
                let (hub, window, source, dialog_cell) = (hub.clone(), window.clone(), source.clone(), dialog_cell.clone());
                move || {
                    // Molina's viewer runs its own timer and saves the page, so close this dialog.
                    if super::viewer::open(&hub, &window, &source) {
                        if let Some(d) = dialog_cell.borrow().as_ref() {
                            d.close();
                        }
                    }
                }
            };
            if mode == "internal" {
                open_internal();
                return;
            }
            // Ask how to open it.
            let alert = adw::AlertDialog::new(Some("How do you want to open it?"), Some("Molina's viewer remembers your page by itself and keeps the timer. Another app is fine too."));
            alert.add_responses(&[("cancel", "Cancel"), ("external", "Another app"), ("molina", "Molina viewer")]);
            alert.set_response_appearance("molina", adw::ResponseAppearance::Suggested);
            alert.set_default_response(Some("molina"));
            let remember = gtk::CheckButton::with_label("Remember my choice (change it in Settings)");
            alert.set_extra_child(Some(&remember));
            let (hub, start) = (hub.clone(), start.clone());
            alert.choose(&window, gio::Cancellable::NONE, move |response| {
                let choice = response.to_string();
                if choice == "cancel" {
                    return;
                }
                if remember.is_active() {
                    let _ = settings::set(&hub.conn, "open_mode", if choice == "molina" { "internal" } else { "external" });
                }
                if choice == "molina" {
                    open_internal();
                } else {
                    open_external();
                    start.emit_clicked();
                }
            });
        }
    });

    // --- Cancel (only before you start) ---
    cancel.connect_clicked({
        let dialog = dialog.clone();
        move |_| {
            dialog.close();
        }
    });

    // --- Finish ---
    {
        let (hub, session, dialog, position) = (hub.clone(), session.clone(), dialog.clone(), position.clone());
        finish.connect_clicked(move |_| {
            let text = position.text().trim().to_string();
            if !text.is_empty() {
                let _ = progress::set_position(&hub.conn, source_id, &text);
            }
            if let Some(id) = session.take() {
                let _ = sessions::finish(&hub.conn, id);
            }
            hub.changed();
            dialog.close();
        });
    }

    // --- Closing while running still saves the time ---
    {
        let (hub, session) = (hub.clone(), session.clone());
        dialog.connect_closed(move |_| {
            if let Some(id) = session.take() {
                let _ = sessions::finish(&hub.conn, id);
                hub.changed();
            }
        });
    }

    // --- Proof ---
    {
        let (hub, window, proof_label) = (hub.clone(), window.clone(), proof_label.clone());
        proof_button.connect_clicked(move |_| {
            let file_dialog = gtk::FileDialog::builder().title("Choose a screenshot or video").build();
            let (hub, proof_label) = (hub.clone(), proof_label.clone());
            file_dialog.open(Some(&window), gio::Cancellable::NONE, move |result| {
                if let Ok(file) = result {
                    if let Some(path) = file.path() {
                        let _ = proofs::add(&hub.conn, source_id, &path, "");
                        proof_label.set_label(&proof_text(&hub, source_id));
                        hub.changed();
                    }
                }
            });
        });
    }

    dialog.present(window);
}

/// Text like "3 proofs saved".
fn proof_text(hub: &Hub, source_id: i64) -> String {
    let n = proofs::count(&hub.conn, source_id).unwrap_or(0);
    format!("{n} proof{} saved", if n == 1 { "" } else { "s" })
}
