//! db.rs - Molina's database.
//!
//! We use SQLite: a whole database stored in ONE file on your computer.
//! It is very fast and needs no server. This file does two things:
//!   1. finds the right place to keep the database file, and
//!   2. creates the tables (like spreadsheets) the first time.

use rusqlite::{Connection, Result};
use std::path::PathBuf;

/// Returns the folder where Molina keeps its data,
/// for example `/home/you/.local/share/molina`.
pub fn data_dir() -> PathBuf {
    // Linux apps keep data in XDG_DATA_HOME, or ~/.local/share if it is not set.
    if let Ok(dir) = std::env::var("XDG_DATA_HOME") {
        return PathBuf::from(dir).join("molina");
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".local/share/molina")
}

/// Opens the database file (creating the folder and file if needed)
/// and makes sure all tables exist.
pub fn open() -> Result<Connection> {
    let dir = data_dir();
    // Make the folder. Ignore the error if it already exists.
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("molina.db"))?;
    create_tables(&conn)?;
    Ok(conn)
}

/// Creates the tables. `IF NOT EXISTS` makes it safe to run every start.
pub fn create_tables(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        -- Something you study: a book, a PDF, a website.
        CREATE TABLE IF NOT EXISTS sources (
            id         INTEGER PRIMARY KEY,
            title      TEXT NOT NULL,
            kind       TEXT NOT NULL,      -- 'book', 'pdf' or 'link'
            location   TEXT NOT NULL,      -- file path or web address
            language   TEXT,               -- e.g. 'Rust', 'Python'
            created_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        -- Where you stopped in each source (one row per source).
        CREATE TABLE IF NOT EXISTS progress (
            source_id  INTEGER PRIMARY KEY REFERENCES sources(id),
            position   TEXT NOT NULL,      -- e.g. 'Chapter 3, page 41'
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        -- Every study session, used for timers, streaks and reports.
        CREATE TABLE IF NOT EXISTS sessions (
            id        INTEGER PRIMARY KEY,
            source_id INTEGER NOT NULL REFERENCES sources(id),
            started   TEXT NOT NULL,
            ended     TEXT
        );
        ",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tables should be created, and creating them twice must not fail.
    #[test]
    fn creates_tables_twice_without_error() {
        // ":memory:" = a temporary database that vanishes after the test.
        let conn = Connection::open_in_memory().unwrap();
        create_tables(&conn).unwrap();
        create_tables(&conn).unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 3);
    }
}
