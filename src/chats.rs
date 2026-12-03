//! chats.rs - saved chats, skills and memory for the AI chat.
//!
//! Messages are stored in Molina, so you can change AI in the middle of a chat:
//! the new AI receives the same history.

use rusqlite::{params, Connection, Result};

/// One message in a chat.
#[derive(Debug, Clone)]
pub struct Message {
    pub id: i64,
    pub role: String,
    pub content: String,
    pub provider: String,
    pub model: String,
}

/// Starts a chat and returns its id.
pub fn create(conn: &Connection, title: &str, skill: &str) -> Result<i64> {
    conn.execute("INSERT INTO chats (title, skill) VALUES (?1, ?2)", params![title, skill])?;
    Ok(conn.last_insert_rowid())
}

/// (id, title) of every chat, newest first.
pub fn list(conn: &Connection) -> Result<Vec<(i64, String)>> {
    let mut stmt = conn.prepare("SELECT id, title FROM chats ORDER BY id DESC LIMIT 100")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect()
}

/// Removes a chat and its messages.
pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM messages WHERE chat_id = ?1", params![id])?;
    conn.execute("DELETE FROM chats WHERE id = ?1", params![id])?;
    Ok(())
}

/// Saves a message.
pub fn add_message(conn: &Connection, chat_id: i64, role: &str, content: &str, provider: &str, model: &str, tokens: i64) -> Result<i64> {
    conn.execute(
        "INSERT INTO messages (chat_id, role, content, provider, model, tokens) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![chat_id, role, content, provider, model, tokens],
    )?;
    Ok(conn.last_insert_rowid())
}

/// All messages of a chat, oldest first.
pub fn messages(conn: &Connection, chat_id: i64) -> Result<Vec<Message>> {
    let mut stmt = conn.prepare("SELECT id, role, content, provider, model FROM messages WHERE chat_id = ?1 ORDER BY id")?;
    let rows = stmt.query_map(params![chat_id], |r| Ok(Message { id: r.get(0)?, role: r.get(1)?, content: r.get(2)?, provider: r.get(3)?, model: r.get(4)? }))?;
    rows.collect()
}

/// A short title from the first words of a message.
pub fn title_from(text: &str) -> String {
    let t: String = text.split_whitespace().take(7).collect::<Vec<_>>().join(" ");
    if t.is_empty() { "New chat".to_string() } else { t.chars().take(48).collect() }
}

/// The skills you can pick (saved instructions). Defaults are added the first time.
pub fn skills(conn: &Connection) -> Result<Vec<(String, String)>> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM ai_skills", [], |r| r.get(0))?;
    if count == 0 {
        for (name, prompt) in [
            ("Coding tutor", "You are a patient coding tutor. Explain simply, give short examples, and say WHY, not only what. Ask one question at the end to check understanding."),
            ("Code reviewer", "You review code like a kind senior engineer. Point out bugs first, then style. Explain each fix briefly. Never rewrite everything."),
            ("Explain like I'm new", "Explain in plain words for a beginner. Use a real-life comparison. Avoid jargon, or explain it when you use it."),
            ("Interview coach", "You are a job interview coach for junior software engineers. Ask one question at a time, then give feedback and a better answer."),
            ("Study planner", "You help plan study. Break topics into small steps and suggest a small project to practice each one."),
        ] {
            add_skill(conn, name, prompt)?;
        }
    }
    let mut stmt = conn.prepare("SELECT name, prompt FROM ai_skills ORDER BY id")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect()
}

/// Adds or replaces a skill.
pub fn add_skill(conn: &Connection, name: &str, prompt: &str) -> Result<()> {
    conn.execute("INSERT INTO ai_skills (name, prompt) VALUES (?1, ?2) ON CONFLICT(name) DO UPDATE SET prompt = ?2", params![name, prompt])?;
    Ok(())
}

/// Remembers a fact about you ("I am learning Rust", "I have a weak laptop").
pub fn add_memory(conn: &Connection, fact: &str) -> Result<()> {
    conn.execute("INSERT INTO ai_memory (fact) VALUES (?1)", params![fact.trim()])?;
    Ok(())
}

/// Every remembered fact.
pub fn memory(conn: &Connection) -> Result<Vec<(i64, String)>> {
    let mut stmt = conn.prepare("SELECT id, fact FROM ai_memory ORDER BY id")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect()
}

/// Forgets a fact.
pub fn forget(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM ai_memory WHERE id = ?1", params![id])?;
    Ok(())
}

/// The system text: the skill, plus your memory when it is switched on.
pub fn system_prompt(conn: &Connection, skill: &str, use_memory: bool) -> String {
    let mut text = skills(conn).ok().and_then(|s| s.into_iter().find(|(n, _)| n == skill).map(|(_, p)| p)).unwrap_or_else(|| "You are a helpful assistant for a student learning to code.".to_string());
    if use_memory {
        let facts: Vec<String> = memory(conn).unwrap_or_default().into_iter().map(|(_, f)| format!("- {f}")).collect();
        if !facts.is_empty() {
            text.push_str(&format!("\n\nThings to remember about the user:\n{}", facts.join("\n")));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        conn
    }

    #[test]
    fn messages_keep_which_ai_answered() {
        let conn = setup();
        let chat = create(&conn, "Ownership", "").unwrap();
        add_message(&conn, chat, "user", "What is ownership?", "", "", 0).unwrap();
        add_message(&conn, chat, "assistant", "Each value has one owner.", "groq", "llama-3.3-70b-versatile", 40).unwrap();
        add_message(&conn, chat, "assistant", "And it is dropped at the end of scope.", "cerebras", "llama-3.3-70b", 20).unwrap();
        let all = messages(&conn, chat).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!((all[1].provider.as_str(), all[2].provider.as_str()), ("groq", "cerebras"));
        delete(&conn, chat).unwrap();
        assert!(messages(&conn, chat).unwrap().is_empty() && list(&conn).unwrap().is_empty());
    }

    #[test]
    fn skills_and_memory_shape_the_system_text() {
        let conn = setup();
        assert!(skills(&conn).unwrap().len() >= 5);
        add_memory(&conn, "I am learning Rust and my laptop is slow").unwrap();
        let with = system_prompt(&conn, "Coding tutor", true);
        assert!(with.contains("coding tutor") && with.contains("learning Rust"));
        assert!(!system_prompt(&conn, "Coding tutor", false).contains("learning Rust"));
        let id = memory(&conn).unwrap()[0].0;
        forget(&conn, id).unwrap();
        assert!(memory(&conn).unwrap().is_empty());
    }

    #[test]
    fn titles_are_short() {
        assert_eq!(title_from("   "), "New chat");
        assert!(title_from("explain what a trait object is and why dyn matters in rust please").split(' ').count() <= 7);
    }
}
