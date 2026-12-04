//! chat.rs - the Chat page: talk to AI models, with your files.
//!
//! Pick a category (Study, Coding, Chat, Vision) and a model, attach files
//! (text, PDF, images), choose a skill, and chat. The chat is saved in Molina.
//! If a model runs out, the chat continues with the next AI and keeps the
//! whole conversation. Each answer shows which AI wrote it.

use super::ai_util;
use crate::{aihub, chats, hub::Hub, settings};
use adw::prelude::*;
use base64::Engine;
use gtk4 as gtk;
use gtk::{gio, glib};
use libadwaita as adw;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A file attached to the next message.
#[derive(Clone)]
enum Attachment {
    Text { name: String, body: String },
    Image { name: String, data_uri: String },
}

const CATEGORIES: [(&str, &str); 5] = [("all", "All"), ("study", "Study"), ("coding", "Coding"), ("chat", "Chat"), ("vision", "Images")];

/// Reads a file chosen by the user into an attachment. Limits keep the app fast and safe.
fn read_attachment(path: &std::path::Path) -> Result<Attachment, String> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string();
    let lower = name.to_lowercase();
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if let Some(mime) = [("png", "image/png"), ("jpg", "image/jpeg"), ("jpeg", "image/jpeg"), ("webp", "image/webp"), ("gif", "image/gif")].iter().find(|(e, _)| lower.ends_with(&format!(".{e}"))).map(|(_, m)| *m) {
        if size > 4_000_000 {
            return Err(format!("{name} is bigger than 4 MB."));
        }
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        return Ok(Attachment::Image { name, data_uri: format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)) });
    }
    if lower.ends_with(".pdf") {
        return super::viewer::pdf_text(path, 40_000).map(|body| Attachment::Text { name, body });
    }
    if size > 400_000 {
        return Err(format!("{name} is bigger than 400 KB."));
    }
    // Other files must be readable text (code, notes, markdown ...).
    match std::fs::read_to_string(path) {
        Ok(body) => Ok(Attachment::Text { name, body: body.chars().take(40_000).collect() }),
        Err(_) => Err(format!("{name} is not a text, PDF or image file. Audio and video are not supported yet.")),
    }
}

/// Builds the Chat page.
pub fn build(hub: &Rc<Hub>, window: &adw::ApplicationWindow) -> gtk::Widget {
    let chat_id: Rc<Cell<i64>> = Rc::new(Cell::new(0));
    let attachments: Rc<RefCell<Vec<Attachment>>> = Rc::new(RefCell::new(Vec::new()));
    let busy = Rc::new(Cell::new(false));

    // ---------- Pickers ----------
    let category = gtk::DropDown::from_strings(&CATEGORIES.iter().map(|c| c.1).collect::<Vec<_>>());
    let model_pick = gtk::DropDown::from_strings(&[]);
    let usage = gtk::Label::builder().halign(gtk::Align::Start).css_classes(vec!["dim-label", "caption"]).wrap(true).xalign(0.0).build();
    let skill_pick = gtk::DropDown::from_strings(&[]);
    let memory_switch = gtk::Switch::builder().active(settings::get_bool(&hub.conn, "ai_memory_on", true)).valign(gtk::Align::Center).build();
    let fallback_switch = gtk::Switch::builder().active(settings::get_bool(&hub.conn, "ai_fallback_on", true)).valign(gtk::Align::Center).build();

    // The models shown in the model list (provider id, model id), filtered by category.
    let shown: Rc<RefCell<Vec<(String, String)>>> = Rc::new(RefCell::new(Vec::new()));
    let fill_models: Rc<dyn Fn()> = {
        let (hub, category, model_pick, shown, usage) = (hub.clone(), category.clone(), model_pick.clone(), shown.clone(), usage.clone());
        Rc::new(move || {
            let wanted = CATEGORIES[category.selected() as usize].0;
            let mut labels: Vec<String> = Vec::new();
            let mut list: Vec<(String, String)> = Vec::new();
            for p in aihub::providers(&hub.conn) {
                let key = ai_util::has_key(&p.id);
                for m in &p.models {
                    if wanted == "all" || m.categories.iter().any(|c| c == wanted) {
                        let flag = if p.unlimited { " ∞" } else { "" };
                        labels.push(format!("{} · {}{}{}", p.name, m.label, flag, if key { "" } else { "  (no key)" }));
                        list.push((p.id.clone(), m.id.clone()));
                    }
                }
            }
            model_pick.set_model(Some(&gtk::StringList::new(&labels.iter().map(|s| s.as_str()).collect::<Vec<_>>())));
            // Select the saved choice if it is in the list.
            if let Some(saved) = settings::get(&hub.conn, "ai_target").ok().flatten().and_then(|t| aihub::Target::parse(&t)) {
                if let Some(at) = list.iter().position(|(p, m)| *p == saved.provider && *m == saved.model) {
                    model_pick.set_selected(at as u32);
                }
            }
            *shown.borrow_mut() = list;
            usage.set_label("");
        })
    };
    let show_usage: Rc<dyn Fn()> = {
        let (hub, model_pick, shown, usage) = (hub.clone(), model_pick.clone(), shown.clone(), usage.clone());
        Rc::new(move || {
            let pick = shown.borrow().get(model_pick.selected() as usize).cloned();
            if let Some((pid, mid)) = pick {
                let _ = settings::set(&hub.conn, "ai_target", &format!("{pid}/{mid}"));
                if let Some(p) = aihub::providers(&hub.conn).into_iter().find(|p| p.id == pid) {
                    let key_note = if ai_util::has_key(&p.id) { String::new() } else { " · no key yet (Settings > AI providers)".to_string() };
                    usage.set_label(&format!("{}: {}{key_note}", p.name, aihub::usage_label(&hub.conn, &p)));
                }
            }
        })
    };

    // ---------- Messages ----------
    let messages_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).margin_top(8).margin_bottom(8).build();
    let scroller = gtk::ScrolledWindow::builder().child(&messages_box).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).css_classes(vec!["molina-card"]).min_content_height(260).build();
    let render: Rc<dyn Fn()> = {
        let (hub, chat_id, messages_box, scroller) = (hub.clone(), chat_id.clone(), messages_box.clone(), scroller.clone());
        Rc::new(move || {
            while let Some(c) = messages_box.first_child() {
                messages_box.remove(&c);
            }
            let list = if chat_id.get() > 0 { chats::messages(&hub.conn, chat_id.get()).unwrap_or_default() } else { vec![] };
            if list.is_empty() {
                messages_box.append(&gtk::Label::builder().label("Ask anything about what you study. Attach a file with the + button.").css_classes(vec!["dim-label"]).margin_top(40).wrap(true).build());
            }
            let mut last_provider = String::new();
            for m in list {
                let mine = m.role == "user";
                let bubble = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).margin_start(10).margin_end(10).halign(if mine { gtk::Align::End } else { gtk::Align::Start }).css_classes(vec!["chip".to_string(), if mine { "chip-imported".to_string() } else { "chip-study".to_string() }]).build();
                bubble.set_width_request(120);
                bubble.append(&gtk::Label::builder().label(&m.content).wrap(true).selectable(true).xalign(0.0).max_width_chars(70).build());
                if !mine {
                    let switched = !last_provider.is_empty() && last_provider != m.provider;
                    let tag = format!("{}{}", if switched { "Continued with " } else { "via " }, if m.provider.is_empty() { "AI".to_string() } else { format!("{} · {}", m.provider, m.model) });
                    bubble.append(&gtk::Label::builder().label(&tag).css_classes(vec!["chip-time"]).xalign(0.0).build());
                    last_provider = m.provider.clone();
                }
                messages_box.append(&bubble);
            }
            // Scroll to the bottom after drawing.
            let adj = scroller.vadjustment();
            glib::idle_add_local_once(move || adj.set_value(adj.upper()));
        })
    };

    // ---------- Chat list ----------
    let chat_pick = gtk::DropDown::from_strings(&[]);
    let chat_ids: Rc<RefCell<Vec<i64>>> = Rc::new(RefCell::new(Vec::new()));
    let fill_chats: Rc<dyn Fn()> = {
        let (hub, chat_pick, chat_ids, chat_id) = (hub.clone(), chat_pick.clone(), chat_ids.clone(), chat_id.clone());
        Rc::new(move || {
            let all = chats::list(&hub.conn).unwrap_or_default();
            let mut titles = vec!["New chat".to_string()];
            titles.extend(all.iter().map(|(_, t)| t.clone()));
            chat_pick.set_model(Some(&gtk::StringList::new(&titles.iter().map(|s| s.as_str()).collect::<Vec<_>>())));
            let mut ids = vec![0];
            ids.extend(all.iter().map(|(id, _)| *id));
            let at = ids.iter().position(|id| *id == chat_id.get()).unwrap_or(0);
            *chat_ids.borrow_mut() = ids;
            chat_pick.set_selected(at as u32);
        })
    };
    let delete_chat = gtk::Button::builder().tooltip_text("Delete this chat").css_classes(vec!["flat", "circular"]).build();
    delete_chat.set_child(Some(&crate::icons::image("trash", 16, "#c0392b")));

    // ---------- Input ----------
    let entry = gtk::Entry::builder().placeholder_text("Type a message...").hexpand(true).build();
    let attach = gtk::Button::builder().tooltip_text("Attach text, PDF or image files").css_classes(vec!["circular"]).build();
    attach.set_child(Some(&crate::icons::image("plus", 18, "#2e9e62")));
    let send = gtk::Button::builder().label("Send").css_classes(vec!["suggested-action", "pill"]).build();
    let chips = gtk::Box::builder().spacing(6).build();
    let status = gtk::Label::builder().halign(gtk::Align::Start).wrap(true).xalign(0.0).css_classes(vec!["dim-label"]).build();
    let input_row = gtk::Box::builder().spacing(8).build();
    for w in [attach.upcast_ref::<gtk::Widget>(), entry.upcast_ref(), send.upcast_ref()] {
        input_row.append(w);
    }

    let draw_chips: Rc<dyn Fn()> = {
        let (attachments, chips) = (attachments.clone(), chips.clone());
        Rc::new(move || {
            while let Some(c) = chips.first_child() {
                chips.remove(&c);
            }
            for a in attachments.borrow().iter() {
                let name = match a {
                    Attachment::Text { name, .. } | Attachment::Image { name, .. } => name.clone(),
                };
                let b = gtk::Button::builder().label(format!("{name}  ✕")).css_classes(vec!["pill".to_string()]).tooltip_text("Remove").build();
                let (attachments_c, chips_c, button_c, name_c) = (attachments.clone(), chips.clone(), b.clone(), name.clone());
                b.connect_clicked(move |_| {
                    attachments_c.borrow_mut().retain(|a| match a {
                        Attachment::Text { name, .. } | Attachment::Image { name, .. } => *name != name_c,
                    });
                    chips_c.remove(&button_c);
                });
                chips.append(&b);
            }
        })
    };
    attach.connect_clicked({
        let (window, attachments, draw_chips, status) = (window.clone(), attachments.clone(), draw_chips.clone(), status.clone());
        move |_| {
            let chooser = gtk::FileDialog::builder().title("Attach files").build();
            let (attachments, draw_chips, status) = (attachments.clone(), draw_chips.clone(), status.clone());
            chooser.open_multiple(Some(&window), gio::Cancellable::NONE, move |result| {
                let Ok(files) = result else { return };
                for i in 0..files.n_items() {
                    if let Some(path) = files.item(i).and_then(|o| o.downcast::<gio::File>().ok()).and_then(|f| f.path()) {
                        match read_attachment(&path) {
                            Ok(a) => attachments.borrow_mut().push(a),
                            Err(e) => status.set_label(&e),
                        }
                    }
                }
                draw_chips();
            });
        }
    });

    // ---------- Sending ----------
    let do_send: Rc<dyn Fn()> = {
        let (hub, chat_id, attachments, busy, entry, status, render, fill_chats, skill_pick, fallback_switch, draw_chips, show_usage) = (
            hub.clone(), chat_id.clone(), attachments.clone(), busy.clone(), entry.clone(), status.clone(), render.clone(), fill_chats.clone(),
            skill_pick.clone(), fallback_switch.clone(), draw_chips.clone(), show_usage.clone(),
        );
        Rc::new(move || {
            if busy.get() {
                return;
            }
            let text = entry.text().trim().to_string();
            if text.is_empty() && attachments.borrow().is_empty() {
                return;
            }
            let Some(first) = ai_util::selected_target(&hub) else {
                status.set_label("No AI is set up yet. Open Settings > AI providers and paste a free API key.");
                return;
            };
            let skills = chats::skills(&hub.conn).unwrap_or_default();
            let skill = skills.get(skill_pick.selected() as usize).map(|s| s.0.clone()).unwrap_or_default();

            // Put the attached files into the message.
            let files = attachments.borrow().clone();
            let mut user_text = text.clone();
            let mut images = Vec::new();
            let mut names = Vec::new();
            for f in &files {
                match f {
                    Attachment::Text { name, body } => {
                        user_text.push_str(&format!("\n\n--- File: {name} ---\n{body}\n--- end of {name} ---"));
                        names.push(name.clone());
                    }
                    Attachment::Image { name, data_uri } => {
                        images.push(data_uri.clone());
                        names.push(name.clone());
                    }
                }
            }
            if chat_id.get() == 0 {
                chat_id.set(chats::create(&hub.conn, &chats::title_from(&text), &skill).unwrap_or(0));
            }
            let history: Vec<(String, String)> = chats::messages(&hub.conn, chat_id.get()).unwrap_or_default().into_iter().map(|m| (m.role, m.content)).collect();
            let shown_text = if names.is_empty() { text.clone() } else { format!("{text}\n[attached: {}]", names.join(", ")) };
            let _ = chats::add_message(&hub.conn, chat_id.get(), "user", &shown_text, "", "", 0);
            entry.set_text("");
            attachments.borrow_mut().clear();
            draw_chips();
            render();
            fill_chats();

            busy.set(true);
            status.set_label("Thinking...");
            let request = ai_util::Request {
                system: ai_util::system_for(&hub, &skill),
                history,
                user_text,
                images,
                first,
                fallback: fallback_switch.is_active(),
            };
            let (hub2, chat, busy2, status2, render2, show_usage2) = (hub.clone(), chat_id.get(), busy.clone(), status.clone(), render.clone(), show_usage.clone());
            ai_util::run(&hub, request, Box::new(move |result| {
                busy2.set(false);
                match result {
                    Ok(answer) => {
                        let _ = chats::add_message(&hub2.conn, chat, "assistant", &answer.text, &answer.provider, &answer.model, answer.tokens);
                        status2.set_label(&answer.notes.join(" "));
                    }
                    Err(message) => status2.set_label(&message),
                }
                render2();
                show_usage2();
            }));
        })
    };
    send.connect_clicked({
        let go = do_send.clone();
        move |_| go()
    });
    entry.connect_activate({
        let go = do_send.clone();
        move |_| go()
    });

    // ---------- Wiring the pickers ----------
    category.connect_selected_notify({
        let (fill_models, show_usage) = (fill_models.clone(), show_usage.clone());
        move |_| {
            fill_models();
            show_usage();
        }
    });
    model_pick.connect_selected_notify({
        let show_usage = show_usage.clone();
        move |_| show_usage()
    });
    chat_pick.connect_selected_notify({
        let (chat_ids, chat_id, render) = (chat_ids.clone(), chat_id.clone(), render.clone());
        move |p| {
            if let Some(id) = chat_ids.borrow().get(p.selected() as usize) {
                if *id != chat_id.get() {
                    chat_id.set(*id);
                    render();
                }
            }
        }
    });
    delete_chat.connect_clicked({
        let (hub, chat_id, render, fill_chats) = (hub.clone(), chat_id.clone(), render.clone(), fill_chats.clone());
        move |_| {
            if chat_id.get() > 0 {
                let _ = chats::delete(&hub.conn, chat_id.get());
                chat_id.set(0);
                render();
                fill_chats();
            }
        }
    });
    memory_switch.connect_active_notify({
        let hub = hub.clone();
        move |s| {
            let _ = settings::set_bool(&hub.conn, "ai_memory_on", s.is_active());
        }
    });
    fallback_switch.connect_active_notify({
        let hub = hub.clone();
        move |s| {
            let _ = settings::set_bool(&hub.conn, "ai_fallback_on", s.is_active());
        }
    });

    // ---------- Layout ----------
    let row1 = gtk::Box::builder().spacing(8).build();
    for w in [category.upcast_ref::<gtk::Widget>(), model_pick.upcast_ref()] {
        row1.append(w);
    }
    model_pick.set_hexpand(true);
    let row2 = gtk::Box::builder().spacing(8).build();
    row2.append(&gtk::Label::builder().label("Skill").build());
    row2.append(&skill_pick);
    row2.append(&gtk::Label::builder().label("Memory").margin_start(8).build());
    row2.append(&memory_switch);
    row2.append(&gtk::Label::builder().label("Continue with another AI if this one runs out").margin_start(8).wrap(true).build());
    row2.append(&fallback_switch);
    let row3 = gtk::Box::builder().spacing(8).build();
    chat_pick.set_hexpand(true);
    row3.append(&chat_pick);
    row3.append(&delete_chat);

    let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).margin_top(16).margin_bottom(16).margin_start(16).margin_end(16).build();
    page.append(&gtk::Label::builder().label("Chat").halign(gtk::Align::Start).css_classes(vec!["title-1"]).build());
    for w in [row3.upcast_ref::<gtk::Widget>(), row1.upcast_ref(), usage.upcast_ref(), row2.upcast_ref(), scroller.upcast_ref(), chips.upcast_ref(), input_row.upcast_ref(), status.upcast_ref()] {
        page.append(w);
    }
    let clamp = adw::Clamp::builder().maximum_size(900).child(&page).vexpand(true).build();

    // Fill everything now and again when data changes (keys, usage).
    let refresh: Rc<dyn Fn()> = {
        let (hub, skill_pick, fill_models, show_usage, fill_chats, render) = (hub.clone(), skill_pick.clone(), fill_models.clone(), show_usage.clone(), fill_chats.clone(), render.clone());
        Rc::new(move || {
            let names: Vec<String> = chats::skills(&hub.conn).unwrap_or_default().into_iter().map(|s| s.0).collect();
            let keep = skill_pick.selected();
            skill_pick.set_model(Some(&gtk::StringList::new(&names.iter().map(|s| s.as_str()).collect::<Vec<_>>())));
            skill_pick.set_selected(keep.min(names.len().saturating_sub(1) as u32));
            fill_models();
            show_usage();
            fill_chats();
            render();
        })
    };
    refresh();
    // Only redraw the small parts when something changes, so typing is never interrupted.
    hub.listen({
        let (fill_models, show_usage) = (fill_models.clone(), show_usage.clone());
        move || {
            fill_models();
            show_usage();
        }
    });
    clamp.upcast()
}
