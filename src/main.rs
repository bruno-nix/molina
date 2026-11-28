//! main.rs - the starting point of Molina.
//!
//! When you run the program, Rust begins at `fn main`.
//! Here we create the app and show one empty window.

mod db;
mod progress;
mod sources;

use libadwaita as adw;
use adw::prelude::*;

/// A unique name for the app. Linux uses it to tell apps apart.
const APP_ID: &str = "io.github.brunonix.Molina";

/// Starts Molina.
fn main() -> adw::glib::ExitCode {
    // Open the database now so problems show up immediately.
    db::open().expect("could not open the Molina database");

    // Create the application object.
    let app = adw::Application::builder().application_id(APP_ID).build();

    // "activate" happens when the app starts. We build the window then.
    app.connect_activate(build_window);

    // Run until the user closes the app.
    app.run()
}

/// Builds and shows the main window.
fn build_window(app: &adw::Application) {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Molina")
        .default_width(900)
        .default_height(600)
        .build();

    window.present();
}
