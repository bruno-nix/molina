//! ai_util.rs - runs one AI request with automatic fallback.
//!
//! Used by the Chat page, the Learn page and the document viewer.
//! If the chosen AI runs out (rate limit or quota) or rejects the key, the
//! request continues with the next AI in your fallback list. The slow network
//! call runs in a helper thread so the window never freezes.

use crate::{aihub, chats, hub::Hub, secrets, settings};
use gtk4 as gtk;
use gtk::{gio, glib};
use std::collections::HashSet;
use std::rc::Rc;

/// What to ask.
pub struct Request {
    pub system: String,
    pub history: Vec<(String, String)>,
    pub user_text: String,
    /// Images as data URIs (only sent to models that can see images).
    pub images: Vec<String>,
    pub first: aihub::Target,
    pub fallback: bool,
}

/// What came back.
pub struct Answer {
    pub text: String,
    pub provider: String,
    pub model: String,
    pub tokens: i64,
    /// Things worth telling you, like "Groq ran out, continued with Cerebras".
    pub notes: Vec<String>,
}

/// Does a provider have a key saved?
pub fn has_key(id: &str) -> bool {
    secrets::load(&secrets::base_dir(), id, true).is_some()
}

/// The AI you picked last (or the first one that has a key).
pub fn selected_target(hub: &Hub) -> Option<aihub::Target> {
    if let Some(t) = settings::get(&hub.conn, "ai_target").ok().flatten().and_then(|t| aihub::Target::parse(&t)) {
        return Some(t);
    }
    aihub::providers(&hub.conn).into_iter().find(|p| has_key(&p.id)).and_then(|p| p.models.first().map(|m| aihub::Target { provider: p.id.clone(), model: m.id.clone() }))
}

/// Picks the model to use on a provider: the chosen one, or a vision model when images are attached.
fn model_for(p: &aihub::Provider, wanted: &str, needs_vision: bool) -> Option<String> {
    let chosen = p.models.iter().find(|m| m.id == wanted);
    if needs_vision {
        return chosen.filter(|m| m.vision).or_else(|| p.models.iter().find(|m| m.vision)).map(|m| m.id.clone());
    }
    Some(chosen.or_else(|| p.models.first())?.id.clone())
}

/// Runs the request. `done` is called once with the answer or a plain-language error.
pub fn run(hub: &Rc<Hub>, req: Request, done: Box<dyn Fn(Result<Answer, String>)>) {
    let providers = aihub::providers(&hub.conn);
    let keys: HashSet<String> = providers.iter().filter(|p| has_key(&p.id)).map(|p| p.id.clone()).collect();
    if keys.is_empty() {
        return done(Err("No AI is set up yet. Open Settings > AI providers and paste a free API key.".to_string()));
    }
    let order = if req.fallback {
        aihub::fallback_order(&hub.conn, &req.first, &|id| keys.contains(id))
    } else if keys.contains(&req.first.provider) {
        vec![req.first.clone()]
    } else {
        vec![]
    };
    if order.is_empty() {
        return done(Err("The AI you picked has no key (or no calls left today). Pick another or turn on fallback.".to_string()));
    }

    let hub = hub.clone();
    glib::spawn_future_local(async move {
        let mut notes: Vec<String> = Vec::new();
        let needs_vision = !req.images.is_empty();
        let base = secrets::base_dir();
        for target in order {
            let Some(provider) = providers.iter().find(|p| p.id == target.provider).cloned() else { continue };
            let Some(model) = model_for(&provider, &target.model, needs_vision) else {
                notes.push(format!("{} cannot read images, skipped.", provider.name));
                continue;
            };
            let Some(key) = secrets::load(&base, &provider.id, true) else { continue };
            let messages = aihub::build_messages(&req.system, &req.history, &req.user_text, &req.images);
            let base_url = provider.base_url.clone();
            let model_for_call = model.clone();
            let result = gio::spawn_blocking(move || aihub::http_chat(&base_url, &key, &model_for_call, &messages)).await;
            match result {
                Ok(Ok(reply)) => {
                    let _ = aihub::record(&hub.conn, &provider.id, reply.tokens, reply.rem_requests, reply.rem_tokens);
                    hub.changed();
                    return done(Ok(Answer { text: reply.text, provider: provider.id, model, tokens: reply.tokens, notes }));
                }
                Ok(Err(e)) => match e.kind {
                    aihub::ErrKind::RateLimit => {
                        let _ = aihub::mark_exhausted(&hub.conn, &provider.id);
                        notes.push(format!("{} ran out for now, continued with the next AI.", provider.name));
                    }
                    aihub::ErrKind::Auth => notes.push(format!("{} rejected the key. Check it in Settings.", provider.name)),
                    aihub::ErrKind::Other => notes.push(format!("{}: {}", provider.name, e.message)),
                },
                Err(_) => notes.push(format!("{}: something went wrong.", provider.name)),
            }
        }
        done(Err(format!("No AI could answer. {}", notes.join(" "))));
    });
}

/// The skill/memory text for a chat.
pub fn system_for(hub: &Hub, skill: &str) -> String {
    chats::system_prompt(&hub.conn, skill, settings::get_bool(&hub.conn, "ai_memory_on", true))
}
