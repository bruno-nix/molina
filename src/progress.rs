//! progress.rs - remembers where you stopped in each source.
//!
//! One row per source in the `progress` table. Saving again replaces
//! the old position, so Molina always knows your latest spot.

use rusqlite::{params, Connection, OptionalExtension, Result};

/// Saves (or updates) where you stopped, e.g. "Chapter 3, page 41".
pub fn set_position(conn: &Connection, source_id: i64, position: &str) -> Result<()> {
    // "ON CONFLICT ... DO UPDATE" = update the row if it already exists.
    conn.execute(
        "INSERT INTO progress (source_id, position) VALUES (?1, ?2)
         ON CONFLICT(source_id) DO UPDATE SET position = ?2, updated_at = datetime('now')",
        params![source_id, position],
    )?;
    Ok(())
}

/// Returns where you stopped, or `None` if you have not started yet.
pub fn get_position(conn: &Connection, source_id: i64) -> Result<Option<String>> {
    conn.query_row(
        "SELECT position FROM progress WHERE source_id = ?1",
        params![source_id],
        |row| row.get(0),
    )
    .optional()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::create_tables, sources};

    #[test]
    fn remembers_latest_position() {
        let conn = Connection::open_in_memory().unwrap();
        create_tables(&conn).unwrap();
        let id = sources::add(&conn, "Book", "Book", None).unwrap();

        assert_eq!(get_position(&conn, id).unwrap(), None);
        set_position(&conn, id, "Chapter 1").unwrap();
        set_position(&conn, id, "Chapter 2").unwrap();
        assert_eq!(get_position(&conn, id).unwrap(), Some("Chapter 2".to_string()));
    }
}
