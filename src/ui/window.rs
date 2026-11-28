//! window.rs - the main window with three tabs: Library, Practice, Reports.
//! The top bar also shows your streak and minutes studied today.

use super::{library, practice, reports};
use crate::{hub::Hub, inbox, sessions};
use adw::prelude::*;
use gtk4 as gtk;
use gtk::glib;
use libadwaita as adw;
use std::rc::Rc;

/// Builds the main window and shows it.
pub fn build(app: &adw::Application, hub: Rc<Hub>) {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Molina")
        .default_width(900)
        .default_height(640)
        .build();

    // The three tabs.
    let stack = adw::ViewStack::new();
    stack.add_titled_with_icon(&library::build(&hub, &window), Some("library"), "Library", "accessories-dictionary-symbolic");
    stack.add_titled_with_icon(&practice::build(&hub), Some("practice"), "Practice", "document-edit-symbolic");
    stack.add_titled_with_icon(&reports::build(&hub, &window), Some("reports"), "Reports", "x-office-spreadsheet-symbolic");

    // The tab switcher lives in the top bar.
    let switcher = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).build();
    let header = adw::HeaderBar::builder().title_widget(&switcher).build();

    // "+" button, only useful on the Library tab.
    let add_button = gtk::Button::builder().icon_name("list-add-symbolic").tooltip_text("Add a study source").build();
    add_button.connect_clicked({
        let (window, hub) = (window.clone(), hub.clone());
        move |_| library::add_source(&window, &hub)
    });
    header.pack_start(&add_button);
    stack.connect_visible_child_name_notify({
        let add_button = add_button.clone();
        move |s| add_button.set_visible(s.visible_child_name().as_deref() == Some("library"))
    });

    // Streak text on the right side of the top bar.
    let streak = gtk::Label::builder().css_classes(vec!["dim-label"]).build();
    header.pack_end(&streak);
    update_streak(&hub, &streak);
    hub.listen({
        let (hub, streak) = (hub.clone(), streak.clone());
        move || update_streak(&hub, &streak)
    });

    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&stack));
    window.set_content(Some(&view));

    // Check for reports from the VS Code extension now and every 20 seconds.
    let _ = inbox::import_all(&hub.conn);
    glib::timeout_add_seconds_local(20, {
        let hub = hub.clone();
        move || {
            if inbox::import_all(&hub.conn).unwrap_or(0) > 0 {
                hub.changed();
            }
            glib::ControlFlow::Continue
        }
    });

    window.present();
}

/// Shows "3 day streak · 25 min today".
fn update_streak(hub: &Hub, label: &gtk::Label) {
    let days = sessions::current_streak(&hub.conn).unwrap_or(0);
    let minutes = sessions::minutes_today(&hub.conn).unwrap_or(0);
    label.set_label(&format!("{days} day streak · {minutes} min today"));
}
