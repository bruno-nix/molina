//! reports.rs - the Reports tab: weak topics, code check and exports.

use crate::{assignments, hub::Hub, inbox, reports};
use adw::prelude::*;
use gtk4 as gtk;
use gtk::gio;
use libadwaita as adw;
use std::rc::Rc;

/// Builds the Reports page.
pub fn build(hub: &Rc<Hub>, window: &adw::ApplicationWindow) -> gtk::Widget {
    // --- Export buttons ---
    let excel = gtk::Button::builder().label("Export Excel").css_classes(vec!["suggested-action", "pill"]).build();
    let pdf = gtk::Button::builder().label("Export PDF").css_classes(vec!["pill"]).build();
    let buttons = gtk::Box::builder().spacing(12).build();
    buttons.append(&excel);
    buttons.append(&pdf);
    let status = gtk::Label::builder().halign(gtk::Align::Start).css_classes(vec!["dim-label"]).wrap(true).build();

    // --- Lists ---
    let weak = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(vec!["boxed-list"]).build();
    let code = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(vec!["boxed-list"]).build();

    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(12)
        .margin_end(12)
        .build();
    page.append(&heading("Topics to review"));
    page.append(&weak);
    page.append(&heading("Code check (VS Code extension)"));
    page.append(&code);
    page.append(&heading("Export"));
    page.append(&buttons);
    page.append(&status);

    let clamp = adw::Clamp::builder().maximum_size(640).child(&page).build();
    let scroller = gtk::ScrolledWindow::builder().child(&clamp).build();

    // Export actions.
    for (button, extension, is_excel) in [(&excel, "xlsx", true), (&pdf, "pdf", false)] {
        button.connect_clicked({
            let (hub, window, status) = (hub.clone(), window.clone(), status.clone());
            move |_| {
                let dialog = gtk::FileDialog::builder()
                    .title("Save report")
                    .initial_name(format!("molina-report.{extension}"))
                    .build();
                let (hub, status) = (hub.clone(), status.clone());
                dialog.save(Some(&window), gio::Cancellable::NONE, move |result| {
                    if let Ok(file) = result {
                        if let Some(path) = file.path() {
                            let outcome = if is_excel {
                                reports::excel(&hub.conn, &path)
                            } else {
                                reports::pdf_report(&hub.conn, &path)
                            };
                            match outcome {
                                Ok(()) => status.set_label(&format!("Saved to {}", path.display())),
                                Err(e) => status.set_label(&format!("Could not save: {e}")),
                            }
                        }
                    }
                });
            }
        });
    }

    hub.listen({
        let (hub, weak, code) = (hub.clone(), weak.clone(), code.clone());
        move || refresh(&hub, &weak, &code)
    });
    refresh(hub, &weak, &code);

    scroller.upcast()
}

/// A small section title.
fn heading(text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).halign(gtk::Align::Start).css_classes(vec!["heading"]).build()
}

/// Removes every row from a list.
fn clear(list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

/// Redraws both lists.
fn refresh(hub: &Rc<Hub>, weak: &gtk::ListBox, code: &gtk::ListBox) {
    clear(weak);
    let topics = assignments::weak_topics(&hub.conn).unwrap_or_default();
    if topics.is_empty() {
        weak.append(&adw::ActionRow::builder().title("Nothing weak yet").subtitle("Failed reviews will show here.").build());
    }
    for (topic, fails, passes) in topics {
        weak.append(
            &adw::ActionRow::builder()
                .title(gtk::glib::markup_escape_text(&topic))
                .subtitle(format!("{fails} failed · {passes} passed. Study this again."))
                .build(),
        );
    }

    clear(code);
    let (typed, flagged) = inbox::totals(&hub.conn).unwrap_or((0, 0));
    let total = typed + flagged;
    let subtitle = if total == 0 {
        "No data yet. Install the Molina VS Code extension.".to_string()
    } else {
        format!("{typed} lines typed by you · {flagged} pasted or suspect ({}% typed)", typed * 100 / total)
    };
    code.append(&adw::ActionRow::builder().title("Authorship").subtitle(subtitle).build());
}
