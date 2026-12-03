//! main.rs - the starting point of Molina.
//!
//! When you run the program, Rust begins at `fn main`.
//! First run: ask where to keep the data (ui/setup.rs). Then open the
//! database, create the app and show the window.
//!
//! The other files are "modules". `mod x;` tells Rust to include x.rs.

mod ai;
mod ai_providers;
mod aihub;
mod chats;
mod assignments; // practice projects
mod calendar;
mod cards; // events: yours, linked calendars, sessions, projects
mod config; // where the data folder is
mod dates; // calendar maths
mod db; // the SQLite database
mod hub; // shares the database between screens
mod icons;
mod integrity; // line icon set
mod ics; // reads .ics calendar files
mod inbox; // reports from the VS Code extension
mod pdf; // tiny PDF writer
mod notes;
mod progress; // where you stopped
mod proofs; // screenshots and videos
mod reminders; // when to remind you
mod repomap; // structure of a GitHub repo
mod reports; // Excel and PDF reports
mod reviewer;
mod secrets; // checks your practice project
mod sessions; // timers and streaks
mod settings; // saved settings
mod sources; // books, PDFs, links
mod state; // summary file for the VS Code extension
mod ui; // everything you see

use adw::prelude::*;
use libadwaita as adw;
use std::rc::Rc;

/// A unique name for the app. Linux uses it to tell apart apps.
const APP_ID: &str = "io.github.brunonix.Molina";

/// Starts Molina.
fn main() -> adw::glib::ExitCode {
    // Create the application object.
    let app = adw::Application::builder().application_id(APP_ID).build();

    // "activate" happens when the app starts.
    app.connect_activate(|app| {
        // Already running? Just bring the window forward.
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }

        // Opens the database and shows the main window.
        let start: Rc<dyn Fn()> = Rc::new({
            let app = app.clone();
            move || {
                let conn = db::open().expect("could not open the Molina database");
                ui::window::build(&app, hub::Hub::new(conn));
            }
        });

        if config::is_set() {
            start();
        } else {
            // First run: choose the data folder first.
            ui::setup::location_window(app, start);
        }
    });

    // Run until the user closes the app.
    app.run()
}
