//! theme.rs - the look of Molina: green accent, rounded cards, soft chips.
//!
//! It uses libadwaita's own colours for backgrounds and text, so light and
//! dark mode both work. Only the accent (green) and the event chips have
//! fixed colours.

use gtk4 as gtk;

/// The CSS text.
const CSS: &str = r#"
@define-color accent_bg_color #1f7a4a;
@define-color accent_color #1f7a4a;

/* ---------- cards ---------- */
.molina-card { background: @card_bg_color; border-radius: 20px; padding: 16px; border: 1px solid alpha(currentColor, 0.08); }
.hero-card   { background: linear-gradient(135deg, #14532d, #2e9e62); color: #ffffff; border-radius: 20px; padding: 16px; }
.dark-card   { background: linear-gradient(160deg, #0b2e1b, #14532d); color: #ffffff; border-radius: 20px; padding: 16px; }
.hero-card .dim-label, .dark-card .dim-label { color: alpha(#ffffff, 0.75); }
.stat-number { font-size: 40px; font-weight: 800; }
.stat-unit   { font-size: 13px; opacity: 0.75; }
.card-title  { font-weight: 700; }
.soft-button { background: alpha(#ffffff, 0.18); color: #ffffff; border-radius: 999px; padding: 6px 14px; }
.soft-button:hover { background: alpha(#ffffff, 0.3); }
.round-icon  { background: alpha(currentColor, 0.08); border-radius: 999px; padding: 8px; }

/* ---------- sidebar ---------- */
.nav-caption { font-size: 11px; font-weight: 700; letter-spacing: 1px; opacity: 0.55; margin: 14px 12px 4px 12px; }
list.nav-list { background: transparent; }
list.nav-list row { border-radius: 12px; margin: 2px 8px; padding: 2px 4px; border-left: 3px solid transparent; }
list.nav-list row:selected { background: alpha(#1f7a4a, 0.14); border-left-color: #1f7a4a; font-weight: 700; }
list.nav-list row:hover:not(:selected) { background: alpha(currentColor, 0.06); }

.top-nav-button { border-radius: 14px; padding: 10px 14px; min-height: 40px; }
.top-nav-button:checked { background: alpha(#1f7a4a, 0.18); font-weight: 700; }

/* ---------- calendar ---------- */
.chip { border-radius: 14px; padding: 6px 8px; color: #1c2b22; }
.chip-study    { background: #cfeedd; }
.chip-task     { background: #d9d2f3; }
.chip-review   { background: #f6d5dc; }
.chip-event    { background: #fde9b8; }
.chip-imported { background: #cfe3f7; }
.chip-title { font-weight: 700; font-size: 12px; }
.chip-time  { font-size: 11px; opacity: 0.75; }
.day-head { border-radius: 14px; padding: 8px 4px; background: alpha(currentColor, 0.06); }
.day-head.selected { background: #14532d; color: #ffffff; }
.day-head .day-num { font-size: 22px; font-weight: 800; }
.day-card { border-radius: 20px; padding: 14px; color: #1c2b22; }
.day-a { background: #d9d2f3; } .day-b { background: #f2cfd6; } .day-c { background: #bfe6df; } .day-d { background: #e8edb8; }
.day-big { font-size: 38px; font-weight: 800; line-height: 1; }
.legend-dot { border-radius: 999px; min-width: 10px; min-height: 10px; }

.chip-mini { padding: 1px 6px; border-radius: 8px; font-size: 11px; }
.chip-done .chip-title { text-decoration: line-through; opacity: 0.55; }
.today-pill { background: #14532d; color: #ffffff; border-radius: 999px; padding: 0 7px; font-weight: 700; }

/* ---------- misc ---------- */
.pill { border-radius: 999px; }
levelbar trough, levelbar block { border-radius: 999px; }
"#;

/// Loads the CSS for the whole app. Call once after GTK starts.
pub fn load() {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(CSS);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}
