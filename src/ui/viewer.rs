//! viewer.rs - Molina's own document viewer (PDF and text files).
//!
//! Open a book here and Molina KNOWS where you are: the page is saved as you
//! read, the study timer runs while the window is open, and when you come
//! back it opens on the page you left. "Ask AI" sends the text of the page
//! you are looking at (only when you press it) to your chosen AI.
//! PDF drawing uses poppler (the same engine as many Linux PDF readers).

use super::ai_util;
use crate::{hub::Hub, icons, progress, sessions, settings, sources::Source};
use adw::prelude::*;
use gtk4 as gtk;
use gtk::glib;
use libadwaita as adw;
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

/// Text of a whole PDF (up to `max` characters). Used for AI attachments too.
pub fn pdf_text(path: &Path, max: usize) -> Result<String, String> {
    let uri = gtk::gio::File::for_path(path).uri();
    let doc = poppler::Document::from_file(&uri, None).map_err(|_| "Could not read that PDF.".to_string())?;
    let mut out = String::new();
    for i in 0..doc.n_pages() {
        if let Some(text) = doc.page(i).and_then(|p| p.text()) {
            out.push_str(&text);
            out.push('\n');
        }
        if out.chars().count() >= max {
            break;
        }
    }
    Ok(out.chars().take(max).collect())
}

/// Can Molina's viewer open this file?
pub fn supports(location: &str) -> bool {
    let lower = location.to_lowercase();
    std::path::Path::new(location).is_file() && (lower.ends_with(".pdf") || ["txt", "md", "rs", "py", "js", "ts", "c", "h", "java", "go", "sh", "toml", "json", "html", "css", "sql"].iter().any(|e| lower.ends_with(&format!(".{e}"))))
}

/// Opens the source in Molina's viewer. Returns false if this kind of file is not supported.
pub fn open(hub: &Rc<Hub>, parent: &adw::ApplicationWindow, source: &Source) -> bool {
    let path = std::path::PathBuf::from(&source.location);
    if !path.is_file() {
        return false;
    }
    let lower = source.location.to_lowercase();
    if lower.ends_with(".pdf") {
        open_pdf(hub, parent, source, &path)
    } else if ["txt", "md", "rs", "py", "js", "ts", "c", "h", "java", "go", "sh", "toml", "json", "html", "css", "sql"].iter().any(|e| lower.ends_with(&format!(".{e}"))) {
        open_text(hub, parent, source, &path)
    } else {
        false
    }
}

/// The shared window frame: header with a timer, "Ask AI" and "Finish".
struct Frame {
    window: adw::Window,
    header: adw::HeaderBar,
    timer: gtk::Label,
}

fn frame(hub: &Rc<Hub>, parent: &adw::ApplicationWindow, source: &Source, context: Rc<dyn Fn() -> String>) -> (Frame, Rc<Cell<Option<i64>>>) {
    let window = adw::Window::builder().transient_for(parent).title(&source.title).default_width(980).default_height(760).build();
    let header = adw::HeaderBar::new();
    let timer = gtk::Label::builder().label("00:00").css_classes(vec!["dim-label"]).build();
    let ask = gtk::Button::builder().label("Ask AI").css_classes(vec!["pill"]).tooltip_text("Ask about what you are reading").build();
    let finish = gtk::Button::builder().label("Finish").css_classes(vec!["suggested-action", "pill"]).build();
    header.pack_end(&finish);
    header.pack_end(&ask);
    header.pack_end(&timer);

    // The study timer runs while this window is open.
    let session = Rc::new(Cell::new(sessions::start(&hub.conn, source.id).ok()));
    let started = Instant::now();
    glib::timeout_add_seconds_local(1, {
        let (timer, session) = (timer.clone(), session.clone());
        move || {
            if session.get().is_none() {
                return glib::ControlFlow::Break;
            }
            let s = started.elapsed().as_secs();
            timer.set_label(&format!("{:02}:{:02}", s / 60, s % 60));
            glib::ControlFlow::Continue
        }
    });

    // Closing the window ends the session, so the time is always saved.
    window.connect_close_request({
        let (hub, session) = (hub.clone(), session.clone());
        move |_| {
            if let Some(id) = session.take() {
                let _ = sessions::finish(&hub.conn, id);
                hub.changed();
            }
            glib::Propagation::Proceed
        }
    });
    finish.connect_clicked({
        let window = window.clone();
        move |_| window.close()
    });
    ask.connect_clicked({
        let (hub, window) = (hub.clone(), window.clone());
        move |_| ask_dialog(&hub, &window, context())
    });
    (Frame { window, header, timer }, session)
}

/// "Ask about this page": a small dialog with your question and the answer.
fn ask_dialog(hub: &Rc<Hub>, window: &adw::Window, context: String) {
    let question = adw::EntryRow::builder().title("Your question (empty = explain this simply)").build();
    let group = adw::PreferencesGroup::new();
    group.add(&question);
    let answer = gtk::Label::builder().wrap(true).selectable(true).xalign(0.0).build();
    let status = gtk::Label::builder().wrap(true).xalign(0.0).css_classes(vec!["dim-label"]).build();
    let go = gtk::Button::builder().label("Ask").halign(gtk::Align::Start).css_classes(vec!["suggested-action", "pill"]).build();
    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).margin_top(12).margin_bottom(18).margin_start(18).margin_end(18).build();
    for w in [group.upcast_ref::<gtk::Widget>(), go.upcast_ref(), status.upcast_ref(), answer.upcast_ref()] {
        content.append(w);
    }
    let dialog = adw::Dialog::builder().title("Ask AI").content_width(560).content_height(520).child(&gtk::ScrolledWindow::builder().child(&content).build()).build();
    go.connect_clicked({
        let (hub, question, answer, status) = (hub.clone(), question.clone(), answer.clone(), status.clone());
        move |_| {
            let Some(first) = ai_util::selected_target(&hub) else {
                status.set_label("No AI is set up yet. Open Settings > AI providers and paste a free API key.");
                return;
            };
            let q = question.text().trim().to_string();
            let q = if q.is_empty() { "Explain this page simply, with one example.".to_string() } else { q };
            status.set_label("Thinking...");
            let request = ai_util::Request {
                system: "You help a student understand the page they are reading. Use the page text. Be short and clear.".to_string(),
                history: vec![],
                user_text: format!("PAGE TEXT:\n{}\n\nQUESTION: {q}", context.chars().take(12_000).collect::<String>()),
                images: vec![],
                first,
                fallback: settings::get_bool(&hub.conn, "ai_fallback_on", true),
            };
            let (answer, status) = (answer.clone(), status.clone());
            ai_util::run(&hub, request, Box::new(move |result| match result {
                Ok(a) => {
                    status.set_label(&format!("via {} · {}. {}", a.provider, a.model, a.notes.join(" ")));
                    answer.set_label(&a.text);
                }
                Err(e) => status.set_label(&e),
            }));
        }
    });
    dialog.present(window);
}

/// A flat icon button for the viewer toolbar.
fn tool(icon: &str, tip: &str) -> gtk::Button {
    let b = gtk::Button::builder().tooltip_text(tip).css_classes(vec!["flat"]).build();
    b.set_child(Some(&icons::image(icon, 18, "#2e9e62")));
    b
}

/// PDF viewer with page tracking.
fn open_pdf(hub: &Rc<Hub>, parent: &adw::ApplicationWindow, source: &Source, path: &Path) -> bool {
    let uri = gtk::gio::File::for_path(path).uri();
    let Ok(doc) = poppler::Document::from_file(&uri, None) else { return false };
    let total = doc.n_pages().max(1);
    let doc = Rc::new(doc);

    // Start on the page you left ("Page 12 of 300").
    let saved = progress::get_position(&hub.conn, source.id).ok().flatten().unwrap_or_default();
    let start_page = saved.split_whitespace().nth(1).and_then(|n| n.parse::<i32>().ok()).unwrap_or(1).clamp(1, total);
    let page = Rc::new(Cell::new(start_page));
    let zoom = Rc::new(Cell::new(1.3_f64));

    let area = gtk::DrawingArea::builder().halign(gtk::Align::Center).margin_top(12).margin_bottom(12).build();
    let current_text: Rc<dyn Fn() -> String> = {
        let (doc, page) = (doc.clone(), page.clone());
        Rc::new(move || doc.page(page.get() - 1).and_then(|p| p.text()).map(|t| t.to_string()).unwrap_or_default())
    };
    let (f, _session) = frame(hub, parent, source, current_text);
    let Frame { window, header, .. } = f;

    let prev = tool("left", "Previous page");
    let next = tool("right", "Next page");
    let zoom_out = gtk::Button::builder().label("A-").tooltip_text("Smaller").css_classes(vec!["flat"]).build();
    let zoom_in = gtk::Button::builder().label("A+").tooltip_text("Bigger").css_classes(vec!["flat"]).build();
    let spin = gtk::SpinButton::with_range(1.0, total as f64, 1.0);
    spin.set_value(start_page as f64);
    let of = gtk::Label::builder().label(format!("of {total}")).css_classes(vec!["dim-label"]).build();
    for w in [prev.upcast_ref::<gtk::Widget>(), spin.upcast_ref(), of.upcast_ref(), next.upcast_ref(), zoom_out.upcast_ref(), zoom_in.upcast_ref()] {
        header.pack_start(w);
    }

    // Drawing the page.
    area.set_draw_func({
        let (doc, page, zoom) = (doc.clone(), page.clone(), zoom.clone());
        move |_, cr, _, _| {
            if let Some(p) = doc.page(page.get() - 1) {
                cr.scale(zoom.get(), zoom.get());
                cr.set_source_rgb(1.0, 1.0, 1.0);
                let (w, h) = p.size();
                cr.rectangle(0.0, 0.0, w, h);
                let _ = cr.fill();
                p.render(cr);
            }
        }
    });
    // Updates the size, saves the position, redraws.
    let update: Rc<dyn Fn()> = {
        let (hub, doc, page, zoom, area, spin, id) = (hub.clone(), doc.clone(), page.clone(), zoom.clone(), area.clone(), spin.clone(), source.id);
        Rc::new(move || {
            if let Some(p) = doc.page(page.get() - 1) {
                let (w, h) = p.size();
                area.set_content_width((w * zoom.get()) as i32);
                area.set_content_height((h * zoom.get()) as i32);
            }
            if spin.value() as i32 != page.get() {
                spin.set_value(page.get() as f64);
            }
            // The position is saved by Molina, not typed by you.
            let _ = progress::set_position(&hub.conn, id, &format!("Page {} of {}", page.get(), total));
            area.queue_draw();
        })
    };
    update();

    let go_to: Rc<dyn Fn(i32)> = {
        let (page, update) = (page.clone(), update.clone());
        Rc::new(move |n| {
            let n = n.clamp(1, total);
            if n != page.get() {
                page.set(n);
                update();
            }
        })
    };
    prev.connect_clicked({
        let (go_to, page) = (go_to.clone(), page.clone());
        move |_| go_to(page.get() - 1)
    });
    next.connect_clicked({
        let (go_to, page) = (go_to.clone(), page.clone());
        move |_| go_to(page.get() + 1)
    });
    spin.connect_value_changed({
        let go_to = go_to.clone();
        move |s| go_to(s.value() as i32)
    });
    for (button, factor) in [(&zoom_out, 0.85), (&zoom_in, 1.18)] {
        let (zoom, update) = (zoom.clone(), update.clone());
        button.connect_clicked(move |_| {
            zoom.set((zoom.get() * factor).clamp(0.5, 4.0));
            update();
        });
    }
    // Keyboard and touch: arrows, page keys, space, and swipes.
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed({
        let (go_to, page) = (go_to.clone(), page.clone());
        move |_, key, _, _| {
            use gtk::gdk::Key;
            match key {
                Key::Right | Key::Page_Down | Key::space => go_to(page.get() + 1),
                Key::Left | Key::Page_Up => go_to(page.get() - 1),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        }
    });
    window.add_controller(keys);
    let swipe = gtk::GestureSwipe::new();
    swipe.connect_swipe({
        let (go_to, page) = (go_to.clone(), page.clone());
        move |_, vx, vy| {
            // A mostly sideways swipe turns the page.
            if vx.abs() > 400.0 && vx.abs() > vy.abs() * 2.0 {
                go_to(page.get() + if vx < 0.0 { 1 } else { -1 });
            }
        }
    });
    area.add_controller(swipe);

    let scroller = gtk::ScrolledWindow::builder().child(&area).vexpand(true).build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&scroller));
    window.set_content(Some(&toolbar));
    window.present();
    true
}

/// Text and code viewer (time is tracked; there are no pages).
fn open_text(hub: &Rc<Hub>, parent: &adw::ApplicationWindow, source: &Source, path: &Path) -> bool {
    let Ok(raw) = std::fs::read_to_string(path) else { return false };
    let text: String = raw.chars().take(2_000_000).collect();
    let context_text = text.clone();
    let current: Rc<dyn Fn() -> String> = Rc::new(move || context_text.clone());
    let (f, _) = frame(hub, parent, source, current);
    let view = gtk::TextView::builder().editable(false).cursor_visible(false).monospace(true).wrap_mode(gtk::WrapMode::WordChar).left_margin(16).right_margin(16).top_margin(12).build();
    view.buffer().set_text(&text);
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&f.header);
    toolbar.set_content(Some(&gtk::ScrolledWindow::builder().child(&view).vexpand(true).build()));
    f.window.set_content(Some(&toolbar));
    f.window.present();
    let _ = RefCell::new(0);
    true
}
