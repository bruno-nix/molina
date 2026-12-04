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
    // 1. The folder the user chose on first run (see config.rs).
    if let Some(dir) = crate::config::chosen_data_dir() {
        return dir;
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());

    // Inside Flatpak, XDG_DATA_HOME points into a private sandbox folder.
    // The VS Code extension cannot see that, so we use the shared folder instead.
    if std::env::var("FLATPAK_ID").is_ok() {
        return PathBuf::from(home).join(".local/share/molina");
    }
    // Linux apps keep data in XDG_DATA_HOME, or ~/.local/share if it is not set.
    if let Ok(dir) = std::env::var("XDG_DATA_HOME") {
        return PathBuf::from(dir).join("molina");
    }
    PathBuf::from(home).join(".local/share/molina")
}

/// Opens the database file (creating the folder and file if needed)
/// and makes sure all tables exist.
pub fn open() -> Result<Connection> {
    let dir = data_dir();
    // Make the folder. Ignore the error if it already exists.
    let _ = std::fs::create_dir_all(&dir);
    // Only you can open your data folder and database.
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    let conn = Connection::open(dir.join("molina.db"))?;
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir.join("molina.db"), std::fs::Permissions::from_mode(0o600));
    }
    create_tables(&conn)?;
    Ok(conn)
}

/// Creates the tables. `IF NOT EXISTS` makes it safe to run every start.
pub fn create_tables(conn: &Connection) -> Result<()> {
    create_base_tables(conn)?;
    migrate(conn)
}

/// Adds columns that older databases do not have yet.
fn migrate(conn: &Connection) -> Result<()> {
    add_column(conn, "code_flags", "project", "TEXT NOT NULL DEFAULT ''")?;
    add_column(conn, "events", "status", "TEXT NOT NULL DEFAULT ''")?;
    add_column(conn, "events", "notes_text", "TEXT NOT NULL DEFAULT ''")?;
    Ok(())
}

/// Adds a column only if it is missing (safe to run every start).
fn add_column(conn: &Connection, table: &str, column: &str, definition: &str) -> Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let names: Vec<String> = stmt.query_map([], |r| r.get::<_, String>(1))?.collect::<Result<_>>()?;
    if !names.iter().any(|n| n == column) {
        conn.execute(&format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"), [])?;
    }
    Ok(())
}

fn create_base_tables(conn: &Connection) -> Result<()> {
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

        -- Screenshots and videos you keep as proof that you studied.
        CREATE TABLE IF NOT EXISTS proofs (
            id         INTEGER PRIMARY KEY,
            source_id  INTEGER NOT NULL REFERENCES sources(id),
            path       TEXT NOT NULL,      -- where Molina stored the copy
            note       TEXT,
            created_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        -- Small projects Molina gives you to practice.
        CREATE TABLE IF NOT EXISTS assignments (
            id         INTEGER PRIMARY KEY,
            source_id  INTEGER REFERENCES sources(id),
            topic      TEXT NOT NULL,      -- used to find weak topics
            title      TEXT NOT NULL,
            folder     TEXT NOT NULL,      -- folder name inside your practice repo
            brief      TEXT NOT NULL,      -- what you must build
            required   TEXT NOT NULL,      -- words that must appear in your code
            run_cmd    TEXT NOT NULL,      -- command Molina runs to test it
            expect     TEXT NOT NULL DEFAULT '', -- text your program must print
            created_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        -- The result of each review of an assignment.
        CREATE TABLE IF NOT EXISTS reviews (
            id            INTEGER PRIMARY KEY,
            assignment_id INTEGER NOT NULL REFERENCES assignments(id),
            passed        INTEGER NOT NULL, -- 1 = passed, 0 = failed
            notes         TEXT NOT NULL,
            created_at    TEXT NOT NULL DEFAULT (datetime('now'))
        );

        -- Code segments reported by the Molina VS Code extension.
        CREATE TABLE IF NOT EXISTS code_flags (
            id         INTEGER PRIMARY KEY,
            workspace  TEXT NOT NULL,
            path       TEXT NOT NULL,
            start_line INTEGER NOT NULL,
            end_line   INTEGER NOT NULL,
            origin     TEXT NOT NULL,      -- 'typed', 'pasted' or 'suspect'
            created_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        -- Small key/value settings, e.g. your GitHub username.
        -- Calendars you linked (Google, Outlook ... through their ICS link).
        CREATE TABLE IF NOT EXISTS calendars (
            id        INTEGER PRIMARY KEY,
            name      TEXT NOT NULL,
            url       TEXT NOT NULL DEFAULT '',   -- empty = imported from a file
            last_sync TEXT
        );

        -- Your own events and tasks, plus events imported from calendars.
        CREATE TABLE IF NOT EXISTS events (
            id          INTEGER PRIMARY KEY,
            calendar_id INTEGER,                  -- NULL = created in Molina
            title       TEXT NOT NULL,
            day         TEXT NOT NULL,            -- YYYY-MM-DD
            start       TEXT NOT NULL DEFAULT '', -- HH:MM or empty (all day)
            end         TEXT NOT NULL DEFAULT '',
            kind        TEXT NOT NULL DEFAULT 'task',
            notes       TEXT NOT NULL DEFAULT ''
        );

        -- Flashcards with spaced repetition (SM-2).
        CREATE TABLE IF NOT EXISTS cards (
            id         INTEGER PRIMARY KEY,
            source_id  INTEGER NOT NULL,
            front      TEXT NOT NULL,
            back       TEXT NOT NULL,
            kind       TEXT NOT NULL DEFAULT 'basic',  -- 'basic' or 'cloze'
            ease       REAL NOT NULL DEFAULT 2.5,
            interval   INTEGER NOT NULL DEFAULT 0,     -- days until the next review
            reps       INTEGER NOT NULL DEFAULT 0,
            lapses     INTEGER NOT NULL DEFAULT 0,
            due        TEXT NOT NULL DEFAULT (date('now', 'localtime')),
            created_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        -- One notes page per source.
        CREATE TABLE IF NOT EXISTS notes (
            source_id  INTEGER PRIMARY KEY,
            body       TEXT NOT NULL DEFAULT '',
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        -- Every report received from the VS Code extension and whether it checked out.
        CREATE TABLE IF NOT EXISTS report_log (
            id          INTEGER PRIMARY KEY,
            workspace   TEXT NOT NULL,
            project     TEXT NOT NULL DEFAULT '',
            status      TEXT NOT NULL,                 -- 'genuine', 'modified' or 'unsigned'
            received_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        -- AI helper: how much of each provider you used today.
        CREATE TABLE IF NOT EXISTS ai_usage (
            provider      TEXT NOT NULL,
            day           TEXT NOT NULL,
            requests      INTEGER NOT NULL DEFAULT 0,
            tokens        INTEGER NOT NULL DEFAULT 0,
            rem_requests  INTEGER,                    -- remaining, as the provider told us
            rem_tokens    INTEGER,
            PRIMARY KEY (provider, day)
        );

        -- Providers you added yourself (any OpenAI-compatible address).
        CREATE TABLE IF NOT EXISTS ai_custom (
            id             TEXT PRIMARY KEY,
            name           TEXT NOT NULL,
            base_url       TEXT NOT NULL,
            model          TEXT NOT NULL,
            unlimited      INTEGER NOT NULL DEFAULT 0,
            daily_requests INTEGER
        );

        -- Chats and their messages (the history stays here, so you can switch AI mid-chat).
        CREATE TABLE IF NOT EXISTS chats (
            id         INTEGER PRIMARY KEY,
            title      TEXT NOT NULL,
            skill      TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS messages (
            id         INTEGER PRIMARY KEY,
            chat_id    INTEGER NOT NULL,
            role       TEXT NOT NULL,                 -- 'user' or 'assistant'
            content    TEXT NOT NULL,
            provider   TEXT NOT NULL DEFAULT '',
            model      TEXT NOT NULL DEFAULT '',
            tokens     INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        -- Skills (saved instructions) and memory (facts the AI should remember about you).
        CREATE TABLE IF NOT EXISTS ai_skills (
            id     INTEGER PRIMARY KEY,
            name   TEXT NOT NULL UNIQUE,
            prompt TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS ai_memory (
            id         INTEGER PRIMARY KEY,
            fact       TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        CREATE TABLE IF NOT EXISTS settings (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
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
        assert_eq!(count, 19);
    }
}
