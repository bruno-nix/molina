//! sources.rs - things you study (books, PDFs, links).
//!
//! A "source" is one row in the `sources` table. This file holds the
//! Rust shape of that row and the functions to add and list sources.

use rusqlite::{params, Connection, Result};

/// One thing you study. `String` is Rust's text type that owns its text.
#[derive(Debug, Clone)]
pub struct Source {
    pub id: i64,
    pub title: String,
    pub kind: String,
    pub location: String,
    /// `Option` means "maybe": it is either `Some(text)` or `None`.
    pub language: Option<String>,
}

/// Guesses what kind of source it is from its location.
pub fn guess_kind(location: &str) -> &'static str {
    let lower = location.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        "link"
    } else if lower.ends_with(".pdf") {
        "pdf"
    } else {
        "book"
    }
}

/// Saves a new source and returns its new id.
pub fn add(
    conn: &Connection,
    title: &str,
    location: &str,
    language: Option<&str>,
) -> Result<i64> {
    // The `?1 ?2 ...` are safe placeholders filled by `params!`.
    conn.execute(
        "INSERT INTO sources (title, kind, location, language) VALUES (?1, ?2, ?3, ?4)",
        params![title, guess_kind(location), location, language],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Returns every source, newest first.
pub fn list(conn: &Connection) -> Result<Vec<Source>> {
    let mut stmt = conn
        .prepare("SELECT id, title, kind, location, language FROM sources ORDER BY id DESC")?;
    // Turn each database row into a `Source`.
    let rows = stmt.query_map([], |row| {
        Ok(Source {
            id: row.get(0)?,
            title: row.get(1)?,
            kind: row.get(2)?,
            location: row.get(3)?,
            language: row.get(4)?,
        })
    })?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::create_tables;

    #[test]
    fn guesses_kind() {
        assert_eq!(guess_kind("https://rust-lang.org"), "link");
        assert_eq!(guess_kind("/home/me/Book.PDF"), "pdf");
        assert_eq!(guess_kind("Rust Notes"), "book");
    }

    #[test]
    fn add_then_list() {
        let conn = Connection::open_in_memory().unwrap();
        create_tables(&conn).unwrap();
        add(&conn, "Rust Book", "https://doc.rust-lang.org/book", Some("Rust")).unwrap();
        let all = list(&conn).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].title, "Rust Book");
        assert_eq!(all[0].kind, "link");
    }
}
