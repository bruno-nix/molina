//! main.rs - the starting point of Molina.
//!
//! When you run the program, Rust begins at `fn main`.
//! Here we open the database, create the app and show the window.
//!
//! The other files are "modules". `mod x;` tells Rust to include x.rs.

mod assignments;
mod calendar;
mod config;
mod dates; // practice projects
mod db; // the SQLite database
mod hub;
mod ics;
mod icons; // shares the database between screens
mod inbox; // reports from the VS Code extension
mod pdf; // tiny PDF writer
mod progress; // where you stopped
mod proofs; // screenshots and videos
mod repomap;
mod reminders;
mod reports; // Excel and PDF reports
mod reviewer;
mod state; // checks your GitHub project
mod sessions; // timers and streaks
mod settings; // saved settings
mod sources; // books, PDFs, links
mod ui; // everything you see

use adw::prelude::*;
use libadwaita as adw;

/// A unique name for the app. Linux uses it to tell apps apart.
const APP_ID: &str = "io.github.brunonix.Molina";

/// Starts Molina.
fn main() -> adw::glib::ExitCode {
    // Open the database now so problems show up immediately.
    let conn = db::open().expect("could not open the Molina database");
    let hub = hub::Hub::new(conn);

    // Create the application object.
    let app = adw::Application::builder().application_id(APP_ID).build();

    // "activate" happens when the app starts. We build the window then.
    app.connect_activate(move |app| ui::window::build(app, hub.clone()));

    // Run until the user closes the app.
    app.run()
}
