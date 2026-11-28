//! main.rs - the starting point of Molina.
//!
//! When you run the program, Rust begins at `fn main`.
//! Here we create the app and show one empty window.

mod assignments;
mod db;
mod inbox;
mod pdf;
mod progress;
mod proofs;
mod sessions;
mod reports;
mod reviewer;
mod settings;
mod sources;
mod window;

use libadwaita as adw;
use adw::prelude::*;
use std::rc::Rc;

/// A unique name for the app. Linux uses it to tell apps apart.
const APP_ID: &str = "io.github.brunonix.Molina";

/// Starts Molina.
fn main() -> adw::glib::ExitCode {
    // Open the database now so problems show up immediately.
    // Rc = shared ownership, so the window and its buttons can all use it.
    let conn = Rc::new(db::open().expect("could not open the Molina database"));

    // Create the application object.
    let app = adw::Application::builder().application_id(APP_ID).build();

    // "activate" happens when the app starts. We build the window then.
    app.connect_activate(move |app| window::build(app, conn.clone()));

    // Run until the user closes the app.
    app.run()
}
