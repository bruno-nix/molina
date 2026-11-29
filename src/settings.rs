//! settings.rs - tiny key/value settings saved in the database.

use rusqlite::{params, Connection, OptionalExtension, Result};

/// Reads a setting, or `None` if it was never saved.
pub fn get(conn: &Connection, key: &str) -> Result<Option<String>> {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0))
        .optional()
}

/// Saves a setting (replacing the old value).
pub fn set(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![key, value],
    )?;
    Ok(())
}

/// Your GitHub username ("" until you set it in the setup or Settings).
pub fn github_user(conn: &Connection) -> String {
    get(conn, "github_user").ok().flatten().unwrap_or_default()
}

/// The name of YOUR practice repo on GitHub (you create it yourself).
pub fn practice_repo(conn: &Connection) -> String {
    get(conn, "practice_repo")
        .ok()
        .flatten()
        .filter(|r| !r.trim().is_empty())
        .unwrap_or_else(|| "molina-practice".to_string())
}

/// Optional folder on your computer where you keep practice projects.
/// If set, reviews use this folder instead of downloading from GitHub.
pub fn practice_local(conn: &Connection) -> Option<String> {
    get(conn, "practice_local").ok().flatten().filter(|p| !p.trim().is_empty())
}

/// Has the first-run setup been finished?
pub fn onboarded(conn: &Connection) -> bool {
    get_bool(conn, "onboarded", false)
}

/// Reads a number setting, or `default` if missing.
pub fn get_i64(conn: &Connection, key: &str, default: i64) -> i64 {
    get(conn, key).ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// Reads a yes/no setting ("1" = yes), or `default` if missing.
pub fn get_bool(conn: &Connection, key: &str, default: bool) -> bool {
    match get(conn, key).ok().flatten() {
        Some(v) => v == "1",
        None => default,
    }
}

/// Saves a yes/no setting.
pub fn set_bool(conn: &Connection, key: &str, value: bool) -> Result<()> {
    set(conn, key, if value { "1" } else { "0" })
}

/// Daily study goal in minutes.
pub fn goal_minutes(conn: &Connection) -> i64 {
    get_i64(conn, "goal_minutes", 30)
}

/// The reminder time as "HH:MM" (default 20:00).
pub fn reminder_time(conn: &Connection) -> String {
    let h = get_i64(conn, "reminder_hour", 20).clamp(0, 23);
    let m = get_i64(conn, "reminder_minute", 0).clamp(0, 59);
    format!("{h:02}:{m:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_replaces() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        assert_eq!(github_user(&conn), "");
        set(&conn, "github_user", "alice").unwrap();
        set(&conn, "github_user", "bob").unwrap();
        assert_eq!(github_user(&conn), "bob");
        assert_eq!(practice_repo(&conn), "molina-practice");
        set(&conn, "practice_repo", "my-work").unwrap();
        assert_eq!(practice_repo(&conn), "my-work");
        assert_eq!(practice_local(&conn), None);
        assert!(!onboarded(&conn));
    }

    #[test]
    fn typed_helpers_use_defaults() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        assert_eq!(goal_minutes(&conn), 30);
        assert_eq!(reminder_time(&conn), "20:00");
        assert!(get_bool(&conn, "reminder_enabled", true));
        set_bool(&conn, "reminder_enabled", false).unwrap();
        assert!(!get_bool(&conn, "reminder_enabled", true));
        set(&conn, "reminder_hour", "7").unwrap();
        set(&conn, "reminder_minute", "5").unwrap();
        assert_eq!(reminder_time(&conn), "07:05");
    }
}
