//! learn.rs - the Learn page (the StudyFetch-style tools, free).
//!
//! Pick a source, then use: Flashcards (spaced repetition), Quiz, Notes, and
//! AI helpers that run on your own computer (Ollama, optional). Everything is
//! saved in your database, per source.

use crate::{ai, cards, dates, hub::Hub, notes, sessions, settings, sources};
use adw::prelude::*;
use gtk4 as gtk;
use gtk::{gio, glib};
use libadwaita as adw;
use std::cell::RefCell;
use std::rc::Rc;

/// A quiz in progress.
struct Quiz {
    cards: Vec<cards::Card>,
    all: Vec<cards::Card>,
    index: usize,
    score: usize,
}

/// Builds the Learn page.
pub fn build(hub: &Rc<Hub>, window: &adw::ApplicationWindow) -> gtk::Widget {
    // ---------- which source ----------
    let list: Rc<RefCell<Vec<sources::Source>>> = Rc::new(RefCell::new(Vec::new()));
    let combo = adw::ComboRow::builder().title("Studying").build();
    let combo_card = adw::PreferencesGroup::new();
    combo_card.add(&combo);

    // The id of the chosen source (None if you have none).
    let current: Rc<dyn Fn() -> Option<i64>> = {
        let (list, combo) = (list.clone(), combo.clone());
        Rc::new(move || list.borrow().get(combo.selected() as usize).map(|s| s.id))
    };

    // ---------- Flashcards ----------
    let fc_count = gtk::Label::builder().halign(gtk::Align::Start).css_classes(vec!["dim-label"]).build();
    let fc_front = gtk::Label::builder().wrap(true).justify(gtk::Justification::Center).css_classes(vec!["title-2"]).vexpand(true).build();
    let fc_back = gtk::Label::builder().wrap(true).justify(gtk::Justification::Center).visible(false).css_classes(vec!["title-4"]).build();
    let reveal = gtk::Button::builder().label("Show answer").halign(gtk::Align::Center).css_classes(vec!["suggested-action", "pill"]).build();
    let grades = gtk::Box::builder().spacing(8).halign(gtk::Align::Center).visible(false).build();
    let grade_buttons: Vec<(cards::Grade, gtk::Button)> = [
        (cards::Grade::Again, "Again", "destructive-action"),
        (cards::Grade::Hard, "Hard", ""),
        (cards::Grade::Good, "Good", "suggested-action"),
        (cards::Grade::Easy, "Easy", ""),
    ]
    .into_iter()
    .map(|(g, label, css)| {
        let b = gtk::Button::builder().label(label).css_classes(vec!["pill".to_string()]).build();
        if !css.is_empty() {
            b.add_css_class(css);
        }
        grades.append(&b);
        (g, b)
    })
    .collect();
    let card_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(14).css_classes(vec!["molina-card"]).height_request(240).build();
    for w in [fc_front.upcast_ref::<gtk::Widget>(), fc_back.upcast_ref(), reveal.upcast_ref(), grades.upcast_ref()] {
        card_box.append(w);
    }
    let add_card = gtk::Button::builder().label("Add card").css_classes(vec!["pill"]).build();
    let import_cards = gtk::Button::builder().label("Import (Anki / Quizlet)").css_classes(vec!["pill"]).build();
    let export_cards = gtk::Button::builder().label("Export").css_classes(vec!["pill"]).build();
    let fc_actions = gtk::Box::builder().spacing(8).build();
    for b in [&add_card, &import_cards, &export_cards] {
        fc_actions.append(b);
    }
    let fc_status = gtk::Label::builder().halign(gtk::Align::Start).wrap(true).css_classes(vec!["dim-label"]).build();
    let fc_page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).margin_top(12).build();
    for w in [fc_count.upcast_ref::<gtk::Widget>(), card_box.upcast_ref(), fc_actions.upcast_ref(), fc_status.upcast_ref()] {
        fc_page.append(w);
    }

    let queue: Rc<RefCell<Vec<cards::Card>>> = Rc::new(RefCell::new(Vec::new()));
    let refresh_cards: Rc<dyn Fn()> = {
        let (hub, current, queue, fc_count, fc_front, fc_back, reveal, grades) =
            (hub.clone(), current.clone(), queue.clone(), fc_count.clone(), fc_front.clone(), fc_back.clone(), reveal.clone(), grades.clone());
        Rc::new(move || {
            fc_back.set_visible(false);
            grades.set_visible(false);
            let Some(id) = current() else {
                fc_front.set_label("Add something to study in the Library first.");
                reveal.set_visible(false);
                fc_count.set_label("");
                return;
            };
            let today = sessions::today(&hub.conn).unwrap_or_default();
            let (total, due) = cards::counts(&hub.conn, id, &today).unwrap_or((0, 0));
            fc_count.set_label(&format!("{total} cards · {due} due today"));
            *queue.borrow_mut() = cards::due(&hub.conn, id, &today, 50).unwrap_or_default();
            match queue.borrow().first() {
                Some(card) => {
                    fc_front.set_label(&card.front);
                    reveal.set_visible(true);
                }
                None => {
                    fc_front.set_label(if total == 0 { "No cards yet.\nAdd one, import a set, or make cards from your notes in the AI tab." } else { "All done for today. Come back tomorrow." });
                    reveal.set_visible(false);
                }
            }
        })
    };
    reveal.connect_clicked({
        let (queue, fc_back, grades, reveal) = (queue.clone(), fc_back.clone(), grades.clone(), reveal.clone());
        move |_| {
            if let Some(card) = queue.borrow().first() {
                fc_back.set_label(&card.back);
                fc_back.set_visible(true);
                grades.set_visible(true);
                reveal.set_visible(false);
            }
        }
    });
    for (grade, button) in &grade_buttons {
        let (hub, queue, refresh, grade) = (hub.clone(), queue.clone(), refresh_cards.clone(), *grade);
        button.connect_clicked(move |_| {
            let card = queue.borrow().first().cloned();
            if let Some(card) = card {
                let today = sessions::today(&hub.conn).unwrap_or_default();
                let _ = cards::review(&hub.conn, &card, grade, &today);
                hub.changed();
            }
            refresh();
        });
    }

    // Add card dialog.
    add_card.connect_clicked({
        let (hub, window, current, refresh) = (hub.clone(), window.clone(), current.clone(), refresh_cards.clone());
        move |_| {
            let Some(id) = current() else { return };
            let front = adw::EntryRow::builder().title("Front (question) - or a sentence with {{c1::hidden word}}").build();
            let back = adw::EntryRow::builder().title("Back (answer)").build();
            let cloze = adw::SwitchRow::builder().title("Fill-in-the-blank card").subtitle("Use {{c1::word}} in the front. The back is filled in for you.").build();
            let group = adw::PreferencesGroup::new();
            for r in [front.upcast_ref::<gtk::Widget>(), back.upcast_ref(), cloze.upcast_ref()] {
                group.add(r);
            }
            let cancel = gtk::Button::builder().label("Cancel").css_classes(vec!["destructive-action", "pill"]).build();
            let save = gtk::Button::builder().label("Add").css_classes(vec!["suggested-action", "pill"]).build();
            let row = gtk::Box::builder().spacing(12).halign(gtk::Align::Center).build();
            row.append(&cancel);
            row.append(&save);
            let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(14).margin_top(12).margin_bottom(18).margin_start(18).margin_end(18).build();
            content.append(&group);
            content.append(&row);
            let dialog = adw::Dialog::builder().title("Add a flashcard").content_width(460).child(&content).build();
            cancel.connect_clicked({
                let d = dialog.clone();
                move |_| {
                    d.close();
                }
            });
            save.connect_clicked({
                let (hub, d, refresh) = (hub.clone(), dialog.clone(), refresh.clone());
                move |_| {
                    let (f, b) = (front.text().trim().to_string(), back.text().trim().to_string());
                    let is_cloze = cloze.is_active();
                    if f.is_empty() || (!is_cloze && b.is_empty()) {
                        return;
                    }
                    let _ = cards::add(&hub.conn, id, &f, &b, if is_cloze { "cloze" } else { "basic" });
                    hub.changed();
                    refresh();
                    d.close();
                }
            });
            dialog.present(&window);
        }
    });
    import_cards.connect_clicked({
        let (hub, window, current, refresh, status) = (hub.clone(), window.clone(), current.clone(), refresh_cards.clone(), fc_status.clone());
        move |_| {
            let Some(id) = current() else { return };
            let chooser = gtk::FileDialog::builder().title("Choose a text export from Anki or Quizlet").build();
            let (hub, refresh, status) = (hub.clone(), refresh.clone(), status.clone());
            chooser.open(Some(&window), gio::Cancellable::NONE, move |result| {
                let Some(path) = result.ok().and_then(|f| f.path()) else { return };
                match std::fs::read_to_string(&path) {
                    Ok(text) => {
                        let found = cards::parse_import(&text);
                        for (front, back) in &found {
                            let _ = cards::add(&hub.conn, id, front, back, "basic");
                        }
                        status.set_label(&format!("Imported {} cards.", found.len()));
                        hub.changed();
                        refresh();
                    }
                    Err(_) => status.set_label("Could not read that file."),
                }
            });
        }
    });
    export_cards.connect_clicked({
        let (hub, window, current, status) = (hub.clone(), window.clone(), current.clone(), fc_status.clone());
        move |_| {
            let Some(id) = current() else { return };
            let chooser = gtk::FileDialog::builder().title("Save cards").initial_name("molina-cards.txt").build();
            let (hub, status) = (hub.clone(), status.clone());
            chooser.save(Some(&window), gio::Cancellable::NONE, move |result| {
                if let Some(path) = result.ok().and_then(|f| f.path()) {
                    let text = cards::export_tsv(&cards::all(&hub.conn, id).unwrap_or_default());
                    status.set_label(&match std::fs::write(&path, text) {
                        Ok(()) => format!("Saved to {}. Import it in Anki or Quizlet (tab separated).", path.display()),
                        Err(e) => format!("Could not save: {e}"),
                    });
                }
            });
        }
    });

    // ---------- Quiz ----------
    let quiz: Rc<RefCell<Option<Quiz>>> = Rc::new(RefCell::new(None));
    let quiz_title = gtk::Label::builder().wrap(true).halign(gtk::Align::Start).css_classes(vec!["title-3"]).build();
    let quiz_options = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
    let quiz_next = gtk::Button::builder().label("Next").halign(gtk::Align::Start).css_classes(vec!["suggested-action", "pill"]).visible(false).build();
    let quiz_start = gtk::Button::builder().label("Start a 5 question quiz").halign(gtk::Align::Start).css_classes(vec!["suggested-action", "pill"]).build();
    let quiz_page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).margin_top(12).build();
    let quiz_card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).css_classes(vec!["molina-card"]).build();
    quiz_card.append(&quiz_title);
    quiz_card.append(&quiz_options);
    quiz_card.append(&quiz_next);
    quiz_page.append(&quiz_card);
    quiz_page.append(&quiz_start);

    let ask_next: Rc<dyn Fn()> = {
        let (hub, quiz, quiz_title, quiz_options, quiz_next, quiz_start) = (hub.clone(), quiz.clone(), quiz_title.clone(), quiz_options.clone(), quiz_next.clone(), quiz_start.clone());
        // `me` lets the answer buttons call "ask the next question".
        let me: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
        let me2 = me.clone();
        let f: Rc<dyn Fn()> = Rc::new(move || {
            while let Some(child) = quiz_options.first_child() {
                quiz_options.remove(&child);
            }
            quiz_next.set_visible(false);
            let mut guard = quiz.borrow_mut();
            let Some(q) = guard.as_mut() else { return };
            if q.index >= q.cards.len() {
                quiz_title.set_label(&format!("Finished! Score: {} of {}.\nCards you missed come back sooner.", q.score, q.cards.len()));
                quiz_start.set_visible(true);
                *guard = None;
                return;
            }
            let card = q.cards[q.index].clone();
            quiz_title.set_label(&format!("{}/{}  {}", q.index + 1, q.cards.len(), card.front));
            let (options, right) = cards::quiz_options(&card, &q.all, glib::monotonic_time() as u64 + q.index as u64);
            let buttons: Vec<gtk::Button> = options.iter().map(|o| gtk::Button::builder().label(o).css_classes(vec!["pill".to_string()]).build()).collect();
            for (i, button) in buttons.iter().enumerate() {
                quiz_options.append(button);
                let (hub, quiz, quiz_next, all_buttons, card, me) = (hub.clone(), quiz.clone(), quiz_next.clone(), buttons.clone(), card.clone(), me2.clone());
                button.connect_clicked(move |_| {
                    let correct = i == right;
                    for (j, b) in all_buttons.iter().enumerate() {
                        b.set_sensitive(false);
                        if j == right {
                            b.add_css_class("suggested-action");
                        } else if j == i {
                            b.add_css_class("destructive-action");
                        }
                    }
                    if let Some(q) = quiz.borrow_mut().as_mut() {
                        q.index += 1;
                        if correct {
                            q.score += 1;
                        } else {
                            let today = sessions::today(&hub.conn).unwrap_or_default();
                            let _ = cards::review(&hub.conn, &card, cards::Grade::Again, &today);
                        }
                    }
                    quiz_next.set_visible(true);
                    let _ = &me;
                });
            }
        });
        *me.borrow_mut() = Some(f.clone());
        f
    };
    quiz_next.connect_clicked({
        let ask = ask_next.clone();
        move |_| ask()
    });
    quiz_start.connect_clicked({
        let (hub, current, quiz, ask, quiz_title, quiz_start) = (hub.clone(), current.clone(), quiz.clone(), ask_next.clone(), quiz_title.clone(), quiz_start.clone());
        move |_| {
            let Some(id) = current() else { return };
            let all = cards::all(&hub.conn, id).unwrap_or_default();
            if all.len() < 2 {
                quiz_title.set_label("You need at least 2 flashcards for a quiz.");
                return;
            }
            // Take up to 5 cards, starting with the ones that are due.
            let today = sessions::today(&hub.conn).unwrap_or_default();
            let mut picked = cards::due(&hub.conn, id, &today, 5).unwrap_or_default();
            for c in &all {
                if picked.len() >= 5 {
                    break;
                }
                if !picked.iter().any(|p| p.id == c.id) {
                    picked.push(c.clone());
                }
            }
            *quiz.borrow_mut() = Some(Quiz { cards: picked, all, index: 0, score: 0 });
            quiz_start.set_visible(false);
            ask();
        }
    });

    // ---------- Notes ----------
    let notes_view = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).left_margin(12).right_margin(12).top_margin(12).bottom_margin(12).vexpand(true).build();
    let loading = Rc::new(std::cell::Cell::new(false)); // true while we fill the box ourselves
    notes_view.buffer().connect_changed({
        let (hub, current, loading) = (hub.clone(), current.clone(), loading.clone());
        move |buffer| {
            if loading.get() {
                return;
            }
            if let Some(id) = current() {
                let (start, end) = buffer.bounds();
                let _ = notes::set(&hub.conn, id, &buffer.text(&start, &end, false));
            }
        }
    });
    let notes_page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).margin_top(12).build();
    notes_page.append(&gtk::Label::builder().label("Notes save automatically. Paste text from a book or website here, then use the AI tab to make cards.").wrap(true).halign(gtk::Align::Start).css_classes(vec!["dim-label"]).build());
    notes_page.append(&gtk::ScrolledWindow::builder().child(&notes_view).vexpand(true).height_request(280).css_classes(vec!["molina-card"]).build());
    let load_notes = {
        let (hub, current, notes_view, loading) = (hub.clone(), current.clone(), notes_view.clone(), loading.clone());
        move || {
            loading.set(true);
            notes_view.buffer().set_text(&current().map(|id| notes::get(&hub.conn, id)).unwrap_or_default());
            loading.set(false);
        }
    };

    // ---------- AI (optional, local) ----------
    let ai_status = gtk::Label::builder().wrap(true).halign(gtk::Align::Start).xalign(0.0).css_classes(vec!["dim-label"]).selectable(true).build();
    let ai_out = gtk::Label::builder().wrap(true).halign(gtk::Align::Start).xalign(0.0).selectable(true).build();
    let make_cards = gtk::Button::builder().label("Make flashcards from my notes").css_classes(vec!["suggested-action", "pill"]).build();
    let summarize = gtk::Button::builder().label("Summarize my notes").css_classes(vec!["pill"]).build();
    let question = adw::EntryRow::builder().title("Ask the tutor about your notes").build();
    let ask_btn = gtk::Button::builder().label("Ask").css_classes(vec!["pill"]).valign(gtk::Align::Center).build();
    question.add_suffix(&ask_btn);
    let q_group = adw::PreferencesGroup::new();
    q_group.add(&question);
    let ai_buttons = gtk::Box::builder().spacing(8).build();
    ai_buttons.append(&make_cards);
    ai_buttons.append(&summarize);
    let ai_page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).margin_top(12).build();
    ai_page.append(&gtk::Label::builder().label("These helpers use the free AI providers you set up in Settings > AI providers (nothing runs on your laptop). Only the notes you choose are sent.").wrap(true).halign(gtk::Align::Start).xalign(0.0).selectable(true).css_classes(vec!["dim-label"]).build());
    for w in [ai_buttons.upcast_ref::<gtk::Widget>(), q_group.upcast_ref(), ai_status.upcast_ref(), ai_out.upcast_ref()] {
        ai_page.append(w);
    }

    // Runs the AI (with automatic fallback) in the background, then calls `done` with the answer.
    let run_ai: Rc<dyn Fn(String, Box<dyn Fn(String)>)> = {
        let (hub, ai_status) = (hub.clone(), ai_status.clone());
        Rc::new(move |prompt: String, done: Box<dyn Fn(String)>| {
            let Some(first) = super::ai_util::selected_target(&hub) else {
                ai_status.set_label("No AI is set up yet. Open Settings > AI providers and paste a free API key.");
                return;
            };
            ai_status.set_label("Thinking...");
            let request = super::ai_util::Request {
                system: "You help a student learn to code. Follow the requested format exactly.".to_string(),
                history: vec![],
                user_text: prompt,
                images: vec![],
                first,
                fallback: settings::get_bool(&hub.conn, "ai_fallback_on", true),
            };
            let ai_status = ai_status.clone();
            super::ai_util::run(&hub, request, Box::new(move |result| match result {
                Ok(answer) => {
                    ai_status.set_label(&answer.notes.join(" "));
                    done(answer.text);
                }
                Err(message) => ai_status.set_label(&message),
            }));
        })
    };
    let notes_text = {
        let (hub, current) = (hub.clone(), current.clone());
        move || current().map(|id| notes::get(&hub.conn, id)).unwrap_or_default()
    };
    make_cards.connect_clicked({
        let (hub, current, run, refresh, ai_status, notes_text) = (hub.clone(), current.clone(), run_ai.clone(), refresh_cards.clone(), ai_status.clone(), notes_text.clone());
        move |_| {
            let (Some(id), text) = (current(), notes_text()) else { return };
            if text.trim().is_empty() {
                ai_status.set_label("Write or paste some notes first (Notes tab).");
                return;
            }
            let (hub, refresh, ai_status) = (hub.clone(), refresh.clone(), ai_status.clone());
            run(ai::cards_prompt(&text, 8), Box::new(move |answer| {
                let found = ai::parse_cards(&answer);
                for (front, back) in &found {
                    let _ = cards::add(&hub.conn, id, front, back, "basic");
                }
                ai_status.set_label(&format!("Added {} flashcards. Check them in the Flashcards tab. AI can make mistakes: read them.", found.len()));
                hub.changed();
                refresh();
            }));
        }
    });
    summarize.connect_clicked({
        let (run, ai_out, ai_status, notes_text) = (run_ai.clone(), ai_out.clone(), ai_status.clone(), notes_text.clone());
        move |_| {
            let text = notes_text();
            if text.trim().is_empty() {
                ai_status.set_label("Write or paste some notes first (Notes tab).");
                return;
            }
            let ai_out = ai_out.clone();
            run(ai::summary_prompt(&text), Box::new(move |answer| ai_out.set_label(&answer)));
        }
    });
    ask_btn.connect_clicked({
        let (run, ai_out, question, notes_text) = (run_ai.clone(), ai_out.clone(), question.clone(), notes_text.clone());
        move |_| {
            let q = question.text().trim().to_string();
            if q.is_empty() {
                return;
            }
            let ai_out = ai_out.clone();
            run(ai::tutor_prompt(&notes_text(), &q), Box::new(move |answer| ai_out.set_label(&answer)));
        }
    });

    // ---------- Tabs ----------
    let stack = adw::ViewStack::new();
    stack.add_titled(&fc_page, Some("cards"), "Flashcards").set_icon_name(Some("view-paged-symbolic"));
    stack.add_titled(&quiz_page, Some("quiz"), "Quiz").set_icon_name(Some("dialog-question-symbolic"));
    stack.add_titled(&notes_page, Some("notes"), "Notes").set_icon_name(Some("document-edit-symbolic"));
    stack.add_titled(&ai_page, Some("ai"), "AI helper").set_icon_name(Some("system-search-symbolic"));
    let switcher = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).build();

    let page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).margin_top(20).margin_bottom(20).margin_start(16).margin_end(16).build();
    page.append(&gtk::Label::builder().label("Learn").halign(gtk::Align::Start).css_classes(vec!["title-1"]).build());
    page.append(&combo_card);
    page.append(&switcher);
    page.append(&stack);
    let clamp = adw::Clamp::builder().maximum_size(820).child(&page).build();
    let scroller = gtk::ScrolledWindow::builder().child(&clamp).build();

    // ---------- Keep everything in sync ----------
    let reload_sources: Rc<dyn Fn()> = {
        let (hub, list, combo, refresh) = (hub.clone(), list.clone(), combo.clone(), refresh_cards.clone());
        Rc::new(move || {
            let keep = list.borrow().get(combo.selected() as usize).map(|s| s.id);
            let all = sources::list(&hub.conn).unwrap_or_default();
            let titles: Vec<&str> = all.iter().map(|s| s.title.as_str()).collect();
            combo.set_model(Some(&gtk::StringList::new(&titles)));
            let at = keep.and_then(|id| all.iter().position(|s| s.id == id)).unwrap_or(0);
            *list.borrow_mut() = all;
            combo.set_selected(at as u32);
            refresh();
        })
    };
    reload_sources();
    load_notes();
    combo.connect_selected_notify({
        let (refresh, load) = (refresh_cards.clone(), load_notes.clone());
        move |_| {
            refresh();
            load();
        }
    });
    hub.listen({
        let reload = reload_sources.clone();
        move || reload()
    });
    let _ = dates::WEEKDAYS;
    scroller.upcast()
}
