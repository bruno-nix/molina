//! notes.rs - one page of notes per source.

use rusqlite::{params, Connection, OptionalExtension, Result};

/// Reads the notes of a source ("" if none).
pub fn get(conn: &Connection, source_id: i64) -> String {
    conn.query_row("SELECT body FROM notes WHERE source_id = ?1", params![source_id], |r| r.get(0))
        .optional()
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// Saves the notes of a source.
pub fn set(conn: &Connection, source_id: i64, body: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO notes (source_id, body) VALUES (?1, ?2)
         ON CONFLICT(source_id) DO UPDATE SET body = ?2, updated_at = datetime('now')",
        params![source_id, body],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_replaces() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        assert_eq!(get(&conn, 1), "");
        set(&conn, 1, "first").unwrap();
        set(&conn, 1, "second").unwrap();
        assert_eq!(get(&conn, 1), "second");
    }
}
