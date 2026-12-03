//! aihub.rs - talks to AI providers (hosted, with API keys; nothing runs on your laptop).
//!
//! * Every provider speaks the OpenAI "chat/completions" format, so one function talks to all.
//! * Usage is counted per day and shown next to each provider. Some providers also
//!   tell us what is left in their response headers; we show that when we get it.
//! * If a model runs out (rate limit / quota), the chat continues with the next
//!   provider in your fallback list. The history lives in Molina, so the new AI
//!   sees the whole conversation.
//!
//! HONEST NOTE: no hosted AI API is unlimited for free. Free tiers have daily
//! or monthly limits. The "Unlimited" badge only appears for providers YOU add
//! and mark as unlimited (for example your own server).
//!
//! SECURITY: keys are read from secrets.rs only when a request is made, travel
//! in an HTTPS header, and are never logged or put in error messages.

use crate::ai_providers::PROVIDERS;
use rusqlite::{params, Connection, OptionalExtension, Result};
use serde_json::{json, Value};
use std::io::Read;
use std::time::Duration;

/// A model you can pick.
#[derive(Clone, Debug)]
pub struct Model {
    pub id: String,
    pub label: String,
    pub categories: Vec<String>,
    pub vision: bool,
}

/// A provider (built in, or one you added).
#[derive(Clone, Debug)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub signup: String,
    pub daily_requests: Option<u32>,
    pub unlimited: bool,
    pub note: String,
    pub custom: bool,
    pub models: Vec<Model>,
}

/// Provider + model.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub provider: String,
    pub model: String,
}

impl Target {
    /// "groq/llama-3.3-70b-versatile"
    pub fn to_text(&self) -> String {
        format!("{}/{}", self.provider, self.model)
    }
    pub fn parse(text: &str) -> Option<Target> {
        let (p, m) = text.split_once('/')?;
        (!p.is_empty() && !m.is_empty()).then(|| Target { provider: p.to_string(), model: m.to_string() })
    }
}

/// Built-in providers plus the ones you added.
pub fn providers(conn: &Connection) -> Vec<Provider> {
    let mut list: Vec<Provider> = PROVIDERS
        .iter()
        .map(|p| Provider {
            id: p.id.to_string(),
            name: p.name.to_string(),
            base_url: p.base_url.to_string(),
            signup: p.signup.to_string(),
            daily_requests: p.daily_requests,
            unlimited: false,
            note: p.note.to_string(),
            custom: false,
            models: p.models.iter().map(|m| Model { id: m.id.to_string(), label: m.label.to_string(), categories: m.categories.iter().map(|c| c.to_string()).collect(), vision: m.vision }).collect(),
        })
        .collect();
    if let Ok(mut stmt) = conn.prepare("SELECT id, name, base_url, model, unlimited, daily_requests FROM ai_custom ORDER BY name") {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?, r.get::<_, Option<i64>>(5)?))) {
            for (id, name, base_url, model, unlimited, daily) in rows.flatten() {
                list.push(Provider {
                    id: format!("custom-{id}"),
                    name,
                    base_url,
                    signup: String::new(),
                    daily_requests: daily.map(|d| d as u32),
                    unlimited: unlimited == 1,
                    note: "Added by you.".to_string(),
                    custom: true,
                    models: vec![Model { id: model.clone(), label: model, categories: vec!["chat".into(), "study".into(), "coding".into()], vision: false }],
                });
            }
        }
    }
    list
}

/// Adds your own OpenAI-compatible provider. Only https (or localhost) addresses are accepted.
pub fn add_custom(conn: &Connection, name: &str, base_url: &str, model: &str, unlimited: bool, daily: Option<i64>) -> std::result::Result<(), String> {
    if !address_is_safe(base_url) {
        return Err("The address must start with https:// (or be localhost).".to_string());
    }
    if name.trim().is_empty() || model.trim().is_empty() {
        return Err("Type a name and a model.".to_string());
    }
    let id: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    conn.execute(
        "INSERT OR REPLACE INTO ai_custom (id, name, base_url, model, unlimited, daily_requests) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, name.trim(), base_url.trim().trim_end_matches('/'), model.trim(), unlimited as i64, daily],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Removes a custom provider.
pub fn remove_custom(conn: &Connection, provider_id: &str) -> Result<()> {
    conn.execute("DELETE FROM ai_custom WHERE id = ?1", params![provider_id.trim_start_matches("custom-")])?;
    Ok(())
}

/// Keys must only travel over https. (Plain http is allowed only to your own computer.)
pub fn address_is_safe(url: &str) -> bool {
    let u = url.trim();
    u.starts_with("https://") || u.starts_with("http://localhost") || u.starts_with("http://127.0.0.1") || u.starts_with("http://[::1]")
}

// ---------------------------------------------------------------------------
// Usage and limits
// ---------------------------------------------------------------------------

/// What we know about today.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    pub requests: i64,
    pub tokens: i64,
    pub rem_requests: Option<i64>,
    pub rem_tokens: Option<i64>,
}

fn today(conn: &Connection) -> String {
    conn.query_row("SELECT date('now', 'localtime')", [], |r| r.get(0)).unwrap_or_default()
}

/// Today's usage for a provider.
pub fn usage_today(conn: &Connection, provider: &str) -> Usage {
    conn.query_row(
        "SELECT requests, tokens, rem_requests, rem_tokens FROM ai_usage WHERE provider = ?1 AND day = ?2",
        params![provider, today(conn)],
        |r| Ok(Usage { requests: r.get(0)?, tokens: r.get(1)?, rem_requests: r.get(2)?, rem_tokens: r.get(3)? }),
    )
    .optional()
    .ok()
    .flatten()
    .unwrap_or_default()
}

/// Counts one request. `rem_*` are the numbers the provider sent back, when it did.
pub fn record(conn: &Connection, provider: &str, tokens: i64, rem_requests: Option<i64>, rem_tokens: Option<i64>) -> Result<()> {
    conn.execute(
        "INSERT INTO ai_usage (provider, day, requests, tokens, rem_requests, rem_tokens) VALUES (?1, ?2, 1, ?3, ?4, ?5)
         ON CONFLICT(provider, day) DO UPDATE SET requests = requests + 1, tokens = tokens + ?3,
             rem_requests = COALESCE(?4, rem_requests), rem_tokens = COALESCE(?5, rem_tokens)",
        params![provider, today(conn), tokens, rem_requests, rem_tokens],
    )?;
    Ok(())
}

/// Marks a provider as used up for today (after a "limit reached" answer).
pub fn mark_exhausted(conn: &Connection, provider: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO ai_usage (provider, day, requests, tokens, rem_requests) VALUES (?1, ?2, 0, 0, 0)
         ON CONFLICT(provider, day) DO UPDATE SET rem_requests = 0",
        params![provider, today(conn)],
    )?;
    Ok(())
}

/// A short sentence for the screen: how much is left.
pub fn usage_label(conn: &Connection, p: &Provider) -> String {
    if p.unlimited {
        return "∞ Unlimited".to_string();
    }
    let u = usage_today(conn, &p.id);
    let tokens = if u.tokens > 0 { format!(" · {} tokens used today", u.tokens) } else { String::new() };
    if let Some(rem) = u.rem_requests {
        let tok = u.rem_tokens.map(|t| format!(", {t} tokens left")).unwrap_or_default();
        return format!("{rem} requests left today{tok}{tokens}");
    }
    match p.daily_requests {
        Some(limit) => format!("{} of about {limit} requests used today (estimate){tokens}", u.requests),
        None => format!("{} requests today · limit not published{tokens}", u.requests),
    }
}

/// True if the provider has no calls left today.
pub fn exhausted(conn: &Connection, p: &Provider) -> bool {
    if p.unlimited {
        return false;
    }
    let u = usage_today(conn, &p.id);
    if u.rem_requests == Some(0) {
        return true;
    }
    p.daily_requests.is_some_and(|limit| u.requests >= limit as i64)
}

/// The order to try: your pick first, then your fallback list. Only providers that
/// have a key and still have calls left.
pub fn fallback_order(conn: &Connection, first: &Target, have_key: &dyn Fn(&str) -> bool) -> Vec<Target> {
    let all = providers(conn);
    let saved = crate::settings::get(conn, "ai_fallback").ok().flatten().unwrap_or_default();
    let mut ids: Vec<String> = vec![first.provider.clone()];
    for id in saved.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    for p in &all {
        if !ids.contains(&p.id) {
            ids.push(p.id.clone());
        }
    }
    let mut out = Vec::new();
    for id in ids {
        let Some(p) = all.iter().find(|p| p.id == id) else { continue };
        if !have_key(&p.id) || exhausted(conn, p) {
            continue;
        }
        // Keep the model you chose for the first provider; otherwise the provider's first model.
        let model = if p.id == first.provider { first.model.clone() } else { p.models.first().map(|m| m.id.clone()).unwrap_or_default() };
        if !model.is_empty() {
            out.push(Target { provider: p.id.clone(), model });
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Messages and the HTTP call
// ---------------------------------------------------------------------------

/// Builds the message list: system text, earlier turns, and your new message (with optional images).
pub fn build_messages(system: &str, history: &[(String, String)], user_text: &str, image_data_uris: &[String]) -> Vec<Value> {
    let mut out = Vec::new();
    if !system.trim().is_empty() {
        out.push(json!({ "role": "system", "content": system }));
    }
    for (role, content) in history {
        out.push(json!({ "role": role, "content": content }));
    }
    if image_data_uris.is_empty() {
        out.push(json!({ "role": "user", "content": user_text }));
    } else {
        let mut parts = vec![json!({ "type": "text", "text": user_text })];
        for uri in image_data_uris {
            parts.push(json!({ "type": "image_url", "image_url": { "url": uri } }));
        }
        out.push(json!({ "role": "user", "content": parts }));
    }
    out
}

/// What went wrong, in a way the app can act on.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum ErrKind {
    /// Rate limit or quota used up: try another provider.
    RateLimit,
    /// Bad or missing key.
    Auth,
    Other,
}

#[derive(Debug, Clone)]
pub struct ChatError {
    pub kind: ErrKind,
    pub message: String,
}

/// A successful answer.
#[derive(Debug, Clone)]
pub struct Reply {
    pub text: String,
    pub tokens: i64,
    pub rem_requests: Option<i64>,
    pub rem_tokens: Option<i64>,
}

/// Maps an HTTP status to what the app should do.
pub fn classify(status: u16) -> ErrKind {
    match status {
        429 | 402 => ErrKind::RateLimit,
        401 | 403 => ErrKind::Auth,
        _ => ErrKind::Other,
    }
}

fn header_number(resp: &ureq::Response, name: &str) -> Option<i64> {
    resp.header(name).and_then(|v| v.trim().split('.').next().and_then(|n| n.parse().ok()))
}

/// Sends the messages to a provider. Run this in a background thread.
/// The key is only used in the Authorization header over HTTPS.
pub fn http_chat(base_url: &str, key: &str, model: &str, messages: &[Value]) -> std::result::Result<Reply, ChatError> {
    if !address_is_safe(base_url) {
        return Err(ChatError { kind: ErrKind::Other, message: "Refusing to send a key over an unencrypted connection.".to_string() });
    }
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(120)).build();
    let body = json!({ "model": model, "messages": messages });
    match agent.post(&url).set("Authorization", &format!("Bearer {key}")).set("Content-Type", "application/json").send_json(body) {
        Ok(resp) => {
            let rem_requests = header_number(&resp, "x-ratelimit-remaining-requests");
            let rem_tokens = header_number(&resp, "x-ratelimit-remaining-tokens");
            let mut raw = String::new();
            resp.into_reader().take(4_000_000).read_to_string(&mut raw).map_err(|_| ChatError { kind: ErrKind::Other, message: "The answer was cut off.".to_string() })?;
            let value: Value = serde_json::from_str(&raw).map_err(|_| ChatError { kind: ErrKind::Other, message: "The provider sent an answer Molina could not read.".to_string() })?;
            let text = value["choices"][0]["message"]["content"].as_str().unwrap_or("").trim().to_string();
            if text.is_empty() {
                return Err(ChatError { kind: ErrKind::Other, message: "The provider sent an empty answer.".to_string() });
            }
            let tokens = value["usage"]["total_tokens"].as_i64().unwrap_or_else(|| (text.len() / 4) as i64);
            Ok(Reply { text, tokens, rem_requests, rem_tokens })
        }
        Err(ureq::Error::Status(code, resp)) => {
            let mut raw = String::new();
            let _ = resp.into_reader().take(20_000).read_to_string(&mut raw);
            let detail = serde_json::from_str::<Value>(&raw).ok().and_then(|v| v["error"]["message"].as_str().or(v["message"].as_str()).map(|s| s.chars().take(200).collect::<String>())).unwrap_or_default();
            Err(ChatError { kind: classify(code), message: format!("Provider answered {code}. {detail}").trim().to_string() })
        }
        Err(_) => Err(ChatError { kind: ErrKind::Other, message: "Could not reach the provider. Check your internet connection.".to_string() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        conn
    }

    /// A tiny fake provider on your own computer that answers once.
    fn fake_server(status_line: &'static str, extra_headers: &'static str, body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 8192];
            let _ = stream.read(&mut buf);
            let response = format!("HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            let _ = stream.write_all(response.as_bytes());
        });
        format!("http://127.0.0.1:{port}")
    }

    #[test]
    fn built_in_providers_exist_and_custom_ones_merge() {
        let conn = setup();
        assert!(providers(&conn).iter().any(|p| p.id == "groq"));
        add_custom(&conn, "My server", "https://ai.example.com/v1", "my-model", true, None).unwrap();
        let mine = providers(&conn).into_iter().find(|p| p.id == "custom-my-server").unwrap();
        assert!(mine.unlimited && mine.custom);
        assert_eq!(usage_label(&conn, &mine), "∞ Unlimited");
        assert!(!exhausted(&conn, &mine));
    }

    #[test]
    fn keys_are_never_sent_over_plain_http_to_other_computers() {
        assert!(address_is_safe("https://api.groq.com/openai/v1"));
        assert!(address_is_safe("http://localhost:11434/v1"));
        assert!(!address_is_safe("http://evil.example.com/v1"));
        let conn = setup();
        assert!(add_custom(&conn, "x", "http://evil.example.com", "m", false, None).is_err());
        assert!(http_chat("http://evil.example.com", "secret", "m", &[]).is_err());
    }

    #[test]
    fn usage_is_counted_and_limits_show() {
        let conn = setup();
        let groq = providers(&conn).into_iter().find(|p| p.id == "groq").unwrap();
        record(&conn, "groq", 120, None, None).unwrap();
        record(&conn, "groq", 80, None, None).unwrap();
        assert!(usage_label(&conn, &groq).starts_with("2 of about 1000 requests used today"));
        record(&conn, "groq", 10, Some(41), Some(5000)).unwrap();
        assert!(usage_label(&conn, &groq).starts_with("41 requests left today, 5000 tokens left"));
        assert!(!exhausted(&conn, &groq));
        mark_exhausted(&conn, "groq").unwrap();
        assert!(exhausted(&conn, &groq));
    }

    #[test]
    fn fallback_skips_providers_without_keys_or_with_no_calls_left() {
        let conn = setup();
        let have = |id: &str| id == "groq" || id == "cerebras" || id == "google";
        let first = Target { provider: "groq".into(), model: "llama-3.3-70b-versatile".into() };
        let order = fallback_order(&conn, &first, &have);
        assert_eq!(order[0], first);
        assert!(order.iter().any(|t| t.provider == "cerebras") && !order.iter().any(|t| t.provider == "mistral"));
        mark_exhausted(&conn, "groq").unwrap();
        assert_eq!(fallback_order(&conn, &first, &have)[0].provider, "google");
    }

    #[test]
    fn messages_include_system_history_and_images() {
        let history = vec![("user".to_string(), "hi".to_string()), ("assistant".to_string(), "hello".to_string())];
        let m = build_messages("be kind", &history, "what is this?", &["data:image/png;base64,AAA".to_string()]);
        assert_eq!(m.len(), 4);
        assert_eq!(m[0]["role"], "system");
        assert_eq!(m[3]["content"][1]["image_url"]["url"], "data:image/png;base64,AAA");
        assert_eq!(build_messages("", &[], "x", &[]).len(), 1);
    }

    #[test]
    fn statuses_map_to_actions() {
        assert_eq!(classify(429), ErrKind::RateLimit);
        assert_eq!(classify(402), ErrKind::RateLimit);
        assert_eq!(classify(401), ErrKind::Auth);
        assert_eq!(classify(500), ErrKind::Other);
    }

    #[test]
    fn a_good_answer_is_read_with_its_limits() {
        let base = fake_server("200 OK", "x-ratelimit-remaining-requests: 41\r\nx-ratelimit-remaining-tokens: 5000\r\n", r#"{"choices":[{"message":{"content":"Hello!"}}],"usage":{"total_tokens":33}}"#);
        let reply = http_chat(&base, "key", "m", &build_messages("", &[], "hi", &[])).unwrap();
        assert_eq!((reply.text.as_str(), reply.tokens, reply.rem_requests, reply.rem_tokens), ("Hello!", 33, Some(41), Some(5000)));
    }

    #[test]
    fn rate_limits_and_bad_keys_are_recognised_and_never_echo_the_key() {
        let base = fake_server("429 Too Many Requests", "", r#"{"error":{"message":"daily limit reached"}}"#);
        let err = http_chat(&base, "SUPERSECRETKEY", "m", &[]).unwrap_err();
        assert_eq!(err.kind, ErrKind::RateLimit);
        assert!(err.message.contains("daily limit reached") && !err.message.contains("SUPERSECRETKEY"));
        let base = fake_server("401 Unauthorized", "", r#"{"error":{"message":"bad key"}}"#);
        assert_eq!(http_chat(&base, "k", "m", &[]).unwrap_err().kind, ErrKind::Auth);
    }
}
