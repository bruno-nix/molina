//! window.rs - the main window: your library of study sources.
//!
//! The window shows either an empty-state message (no sources yet)
//! or a list of everything you study, with where you stopped.

use crate::{progress, sources};
use adw::prelude::*;
use gtk4 as gtk;
use libadwaita as adw;
use rusqlite::Connection;
use std::rc::Rc;

/// Builds the main window and shows it.
/// `Rc` lets several buttons share the same database connection.
pub fn build(app: &adw::Application, conn: Rc<Connection>) {
    // The list of sources, drawn as a card-style list.
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(vec!["boxed-list"])
        .build();

    // Keep the list a comfortable width on big screens.
    let clamp = adw::Clamp::builder()
        .maximum_size(640)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(12)
        .margin_end(12)
        .child(&list)
        .build();
    let scroller = gtk::ScrolledWindow::builder().child(&clamp).build();

    // Shown when there is nothing to list yet.
    let empty = adw::StatusPage::builder()
        .icon_name("accessories-dictionary-symbolic")
        .title("No study sources yet")
        .description("Add a book, PDF or link to begin.")
        .build();

    // A Stack shows one child at a time: the empty page OR the list.
    let stack = gtk::Stack::new();
    stack.add_named(&empty, Some("empty"));
    stack.add_named(&scroller, Some("list"));

    // Top bar with one "add" button.
    let add_button = gtk::Button::builder()
        .icon_name("list-add-symbolic")
        .tooltip_text("Add a study source")
        .build();
    let header = adw::HeaderBar::new();
    header.pack_start(&add_button);

    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&stack));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Molina")
        .default_width(900)
        .default_height(600)
        .content(&view)
        .build();

    refresh(&conn, &list, &stack);

    // When "add" is clicked, open the add dialog.
    {
        let (conn, list, stack, window) =
            (conn.clone(), list.clone(), stack.clone(), window.clone());
        add_button.connect_clicked(move |_| show_add_dialog(&window, &conn, &list, &stack));
    }

    window.present();
}

/// Rebuilds the list from the database.
fn refresh(conn: &Connection, list: &gtk::ListBox, stack: &gtk::Stack) {
    // Remove old rows first.
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }

    let items = sources::list(conn).unwrap_or_default();
    for s in &items {
        let position = progress::get_position(conn, s.id)
            .ok()
            .flatten()
            .unwrap_or_else(|| "Not started".to_string());
        let language = s.language.clone().unwrap_or_else(|| "No language".to_string());
        let subtitle = format!("{language} · {position}");

        // Titles are shown as markup, so escape special characters.
        let row = adw::ActionRow::builder()
            .title(gtk::glib::markup_escape_text(&s.title))
            .subtitle(gtk::glib::markup_escape_text(&subtitle))
            .build();
        list.append(&row);
    }

    stack.set_visible_child_name(if items.is_empty() { "empty" } else { "list" });
}

/// Shows the "add a study source" dialog.
fn show_add_dialog(
    window: &adw::ApplicationWindow,
    conn: &Rc<Connection>,
    list: &gtk::ListBox,
    stack: &gtk::Stack,
) {
    let title = adw::EntryRow::builder().title("Title").build();
    let location = adw::EntryRow::builder().title("File path or web link").build();
    let language = adw::EntryRow::builder().title("Language (optional)").build();

    let group = adw::PreferencesGroup::new();
    group.add(&title);
    group.add(&location);
    group.add(&language);

    let save = gtk::Button::builder()
        .label("Add")
        .halign(gtk::Align::Center)
        .css_classes(vec!["suggested-action", "pill"])
        .build();

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(12)
        .margin_bottom(18)
        .margin_start(18)
        .margin_end(18)
        .build();
    content.append(&group);
    content.append(&save);

    let dialog = adw::Dialog::builder()
        .title("Add a study source")
        .content_width(420)
        .child(&content)
        .build();

    {
        let (conn, list, stack, dialog) =
            (conn.clone(), list.clone(), stack.clone(), dialog.clone());
        save.connect_clicked(move |_| {
            let name = title.text().trim().to_string();
            // A title is required. Do nothing if it is empty.
            if name.is_empty() {
                return;
            }
            let place = location.text().trim().to_string();
            let lang = language.text().trim().to_string();
            let lang = if lang.is_empty() { None } else { Some(lang) };

            let _ = sources::add(&conn, &name, &place, lang.as_deref());
            refresh(&conn, &list, &stack);
            dialog.close();
        });
    }

    dialog.present(window);
}
