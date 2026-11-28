//! proofs.rs - screenshots and videos that prove you studied.
//!
//! Molina COPIES the file into its own folder, so the proof stays safe
//! even if you move or delete the original.

use crate::db;
use rusqlite::{params, Connection};
use std::error::Error;
use std::path::Path;

/// Copies `file` into Molina's proofs folder and records it.
pub fn add(conn: &Connection, source_id: i64, file: &Path, note: &str) -> Result<i64, Box<dyn Error>> {
    let folder = db::data_dir().join("proofs");
    std::fs::create_dir_all(&folder)?;

    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("proof");
    // A unique name: source id + time + original name.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    let target = folder.join(format!("{source_id}-{stamp}-{name}"));
    std::fs::copy(file, &target)?;

    conn.execute(
        "INSERT INTO proofs (source_id, path, note) VALUES (?1, ?2, ?3)",
        params![source_id, target.to_string_lossy(), note],
    )?;
    Ok(conn.last_insert_rowid())
}

/// How many proofs you saved for a source.
pub fn count(conn: &Connection, source_id: i64) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM proofs WHERE source_id = ?1",
        params![source_id],
        |r| r.get(0),
    )
}
