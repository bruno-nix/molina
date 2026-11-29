//! reports.rs - the Reports tab: weak topics, code check and exports.

use crate::{assignments, hub::Hub, inbox, repomap, reports, settings};
use adw::prelude::*;
use gtk4 as gtk;
use gtk::{gio, glib};
use std::cell::RefCell;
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


    // --- Repo map (idea from OpenFlowKit): paste a repo, see its structure ---
    let repo_entry = adw::EntryRow::builder()
        .title("GitHub repo (owner/repo)")
        .text({
            let user = settings::github_user(&hub.conn);
            if user.is_empty() { String::new() } else { format!("{user}/{}", settings::practice_repo(&hub.conn)) }
        })
        .build();
    let repo_group = adw::PreferencesGroup::new();
    repo_group.add(&repo_entry);
    let map_button = gtk::Button::builder().label("Map repo").css_classes(vec!["pill"]).build();
    let copy_button = gtk::Button::builder().label("Copy Mermaid").css_classes(vec!["pill"]).sensitive(false).build();
    let map_buttons = gtk::Box::builder().spacing(12).build();
    map_buttons.append(&map_button);
    map_buttons.append(&copy_button);
    let map_status = gtk::Label::builder().halign(gtk::Align::Start).css_classes(vec!["dim-label"]).build();
    let map_label = gtk::Label::builder().selectable(true).xalign(0.0).css_classes(vec!["monospace"]).build();
    let map_scroll = gtk::ScrolledWindow::builder()
        .child(&map_label)
        .max_content_height(300)
        .propagate_natural_height(true)
        .visible(false)
        .build();
    let mermaid: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));

    map_button.connect_clicked({
        let (entry, status, label, scroll, copy, mermaid) =
            (repo_entry.clone(), map_status.clone(), map_label.clone(), map_scroll.clone(), copy_button.clone(), mermaid.clone());
        move |button| {
            let Some((owner, repo)) = repomap::parse_repo(&entry.text()) else {
                status.set_label("Type it like owner/repo.");
                return;
            };
            button.set_sensitive(false);
            status.set_label("Downloading...");
            let (button, status, label, scroll, copy, mermaid) =
                (button.clone(), status.clone(), label.clone(), scroll.clone(), copy.clone(), mermaid.clone());
            glib::spawn_future_local(async move {
                // The download runs in a helper thread so the window stays smooth.
                let (o, r) = (owner.clone(), repo.clone());
                match gio::spawn_blocking(move || repomap::list_files(&o, &r)).await {
                    Ok(Ok(files)) => {
                        let root = repomap::build(&files, &repo);
                        label.set_label(&repomap::to_text(&root, 300));
                        *mermaid.borrow_mut() = repomap::to_mermaid(&root, 80);
                        scroll.set_visible(true);
                        copy.set_sensitive(true);
                        status.set_label(&format!("{} files in {owner}/{repo}", repomap::count_files(&root)));
                    }
                    Ok(Err(message)) => status.set_label(&message),
                    Err(_) => status.set_label("Something went wrong."),
                }
                button.set_sensitive(true);
            });
        }
    });
    copy_button.connect_clicked({
        let mermaid = mermaid.clone();
        move |button| {
            // Wrapped in a code block so GitHub draws it as a diagram.
            button.clipboard().set_text(&format!("```mermaid\n{}\n```", mermaid.borrow()));
        }
    });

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
    page.append(&heading("Repo map"));
    page.append(&repo_group);
    page.append(&map_buttons);
    page.append(&map_status);
    page.append(&map_scroll);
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
