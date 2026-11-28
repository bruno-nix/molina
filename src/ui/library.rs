//! library.rs - the Library tab: everything you study.
//!
//! Shows each source with its language and where you stopped.
//! "Study" opens the study dialog. The "+" button adds a new source.

use crate::{hub::Hub, progress, proofs, sources};
use super::study;
use adw::prelude::*;
use gtk4 as gtk;
use libadwaita as adw;
use std::rc::Rc;

/// Builds the Library page.
pub fn build(hub: &Rc<Hub>, window: &adw::ApplicationWindow) -> gtk::Widget {
    // The list of sources, drawn as a card-style list.
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(vec!["boxed-list"])
        .valign(gtk::Align::Start)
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
    let add_first = gtk::Button::builder()
        .label("Add a source")
        .halign(gtk::Align::Center)
        .css_classes(vec!["suggested-action", "pill"])
        .build();
    let empty = adw::StatusPage::builder()
        .icon_name("accessories-dictionary-symbolic")
        .title("No study sources yet")
        .description("Add a book, PDF or link to begin.")
        .child(&add_first)
        .build();

    // A Stack shows one child at a time: the empty page OR the list.
    let stack = gtk::Stack::new();
    stack.add_named(&empty, Some("empty"));
    stack.add_named(&scroller, Some("list"));

    // Redraw whenever data changes anywhere.
    {
        let (hub2, list, stack, window) = (hub.clone(), list.clone(), stack.clone(), window.clone());
        hub.listen(move || refresh(&hub2, &window, &list, &stack));
    }
    refresh(hub, window, &list, &stack);

    add_first.connect_clicked({
        let (hub, window) = (hub.clone(), window.clone());
        move |_| show_add_dialog(&window, &hub)
    });

    stack.upcast()
}

/// Opens the add dialog. The window shell calls this from its "+" button.
pub fn add_source(window: &adw::ApplicationWindow, hub: &Rc<Hub>) {
    show_add_dialog(window, hub);
}

/// Rebuilds the list from the database.
fn refresh(hub: &Rc<Hub>, window: &adw::ApplicationWindow, list: &gtk::ListBox, stack: &gtk::Stack) {
    // Remove old rows first.
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }

    let items = sources::list(&hub.conn).unwrap_or_default();
    for s in &items {
        let position = progress::get_position(&hub.conn, s.id)
            .ok()
            .flatten()
            .unwrap_or_else(|| "Not started".to_string());
        let language = s.language.clone().unwrap_or_else(|| "No language".to_string());
        let proof_count = proofs::count(&hub.conn, s.id).unwrap_or(0);
        let subtitle = format!("{language} · {position} · {proof_count} proofs");

        // Titles are shown as markup, so escape special characters.
        let row = adw::ActionRow::builder()
            .title(gtk::glib::markup_escape_text(&s.title))
            .subtitle(gtk::glib::markup_escape_text(&subtitle))
            .build();

        let study_button = gtk::Button::builder()
            .label("Study")
            .valign(gtk::Align::Center)
            .css_classes(vec!["suggested-action"])
            .build();
        study_button.connect_clicked({
            let (hub, window, s) = (hub.clone(), window.clone(), s.clone());
            move |_| study::show(&hub, &window, &s)
        });
        row.add_suffix(&study_button);
        list.append(&row);
    }

    stack.set_visible_child_name(if items.is_empty() { "empty" } else { "list" });
}

/// Fills the title (if empty) and the location from a chosen file.
fn use_file(title: &adw::EntryRow, location: &adw::EntryRow, path: &std::path::Path) {
    location.set_text(&path.to_string_lossy());
    if title.text().trim().is_empty() {
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            title.set_text(&stem.replace(['_', '-'], " "));
        }
    }
}

/// Shows the "add a study source" dialog.
/// You can: press the folder button, drag a file onto the dialog, or paste a link.
fn show_add_dialog(window: &adw::ApplicationWindow, hub: &Rc<Hub>) {
    let title = adw::EntryRow::builder().title("Title").build();
    let location = adw::EntryRow::builder().title("File or web link").build();
    let language = adw::EntryRow::builder().title("Language (optional)").build();

    // Folder button inside the location row: opens the file chooser.
    let browse = gtk::Button::builder()
        .icon_name("document-open-symbolic")
        .tooltip_text("Choose a file")
        .valign(gtk::Align::Center)
        .css_classes(vec!["flat"])
        .build();
    location.add_suffix(&browse);
    browse.connect_clicked({
        let (window, title, location) = (window.clone(), title.clone(), location.clone());
        move |_| {
            let chooser = gtk::FileDialog::builder().title("Choose a book or document").build();
            let (title, location) = (title.clone(), location.clone());
            chooser.open(Some(&window), gtk::gio::Cancellable::NONE, move |result| {
                if let Ok(file) = result {
                    if let Some(path) = file.path() {
                        use_file(&title, &location, &path);
                    }
                }
            });
        }
    });

    let group = adw::PreferencesGroup::builder()
        .description("Press the folder button, drag a file onto this window, or paste a web link.")
        .build();
    group.add(&title);
    group.add(&location);
    group.add(&language);

    // Two buttons: a red Cancel and the main Add.
    let cancel = gtk::Button::builder()
        .label("Cancel")
        .css_classes(vec!["destructive-action", "pill"])
        .build();
    let save = gtk::Button::builder()
        .label("Add")
        .css_classes(vec!["suggested-action", "pill"])
        .build();
    let buttons = gtk::Box::builder().spacing(12).halign(gtk::Align::Center).build();
    buttons.append(&cancel);
    buttons.append(&save);

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(12)
        .margin_bottom(18)
        .margin_start(18)
        .margin_end(18)
        .build();
    content.append(&group);
    content.append(&buttons);

    // Dropping a file anywhere on the dialog fills the form.
    let drop = gtk::DropTarget::new(gtk::gdk::FileList::static_type(), gtk::gdk::DragAction::COPY);
    drop.connect_drop({
        let (title, location) = (title.clone(), location.clone());
        move |_, value, _, _| {
            if let Ok(list) = value.get::<gtk::gdk::FileList>() {
                if let Some(path) = list.files().first().and_then(|f| f.path()) {
                    use_file(&title, &location, &path);
                    return true;
                }
            }
            false
        }
    });
    content.add_controller(drop);

    let dialog = adw::Dialog::builder()
        .title("Add a study source")
        .content_width(440)
        .child(&content)
        .build();

    cancel.connect_clicked({
        let dialog = dialog.clone();
        move |_| {
            dialog.close();
        }
    });

    {
        let (hub, dialog) = (hub.clone(), dialog.clone());
        save.connect_clicked(move |_| {
            let place = location.text().trim().to_string();
            // Use the file name as the title if you left it empty.
            let name = {
                let t = title.text().trim().to_string();
                if t.is_empty() { place.clone() } else { t }
            };
            // Something is required: a title or a location.
            if name.is_empty() {
                return;
            }
            let place = if place.is_empty() { name.clone() } else { place };
            let lang = language.text().trim().to_string();
            let lang = if lang.is_empty() { None } else { Some(lang) };

            let _ = sources::add(&hub.conn, &name, &place, lang.as_deref());
            hub.changed();
            dialog.close();
        });
    }

    dialog.present(window);
}
