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

/// Your GitHub username. Molina checks `github.com/<user>/molina-practice`.
pub fn github_user(conn: &Connection) -> String {
    get(conn, "github_user").ok().flatten().unwrap_or_else(|| "bruno-nix".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_replaces() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        assert_eq!(github_user(&conn), "bruno-nix");
        set(&conn, "github_user", "alice").unwrap();
        set(&conn, "github_user", "bob").unwrap();
        assert_eq!(github_user(&conn), "bob");
    }
}
