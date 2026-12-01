//! inbox.rs - receives reports from the Molina VS Code extension.
//!
//! The extension writes a small JSON file into Molina's `inbox` folder.
//! Molina reads each file, saves what it says about your code
//! (typed by you vs pasted/suspect), then moves the file to `inbox/done`.

use crate::{db, integrity};
use rusqlite::{params, Connection};
use serde::Deserialize;
use std::error::Error;

/// One stretch of lines in a file, and where it came from.
#[derive(Debug, Deserialize)]
struct Segment {
    path: String,
    start: i64,
    end: i64,
    /// "typed", "pasted" or "suspect".
    origin: String,
}

/// Which project a report belongs to.
#[derive(Debug, Deserialize, Default)]
struct ProjectInfo {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
}

/// A full report from the extension.
#[derive(Debug, Deserialize)]
struct Report {
    workspace: String,
    #[serde(default)]
    project: ProjectInfo,
    segments: Vec<Segment>,
}

/// Saves one report (JSON text) and checks its signature.
/// Returns how many segments were saved. A report with a bad or missing
/// signature is still saved, but it is flagged in the report log.
pub fn import_json(conn: &Connection, json: &str, key: &[u8]) -> Result<usize, Box<dyn Error>> {
    let value: serde_json::Value = serde_json::from_str(json)?;
    let status = match integrity::verify(&value, key) {
        integrity::Verdict::Genuine => "genuine",
        integrity::Verdict::Modified => "modified",
        integrity::Verdict::Unsigned => "unsigned",
    };
    let report: Report = serde_json::from_value(value)?;

    // A report is the FULL current picture of ONE project, so replace only that project's old data.
    conn.execute(
        "DELETE FROM code_flags WHERE workspace = ?1 AND project = ?2",
        params![report.workspace, report.project.id],
    )?;
    for s in &report.segments {
        // Only accept the three known origins.
        if !["typed", "pasted", "suspect"].contains(&s.origin.as_str()) {
            continue;
        }
        conn.execute(
            "INSERT INTO code_flags (workspace, path, start_line, end_line, origin, project)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![report.workspace, s.path, s.start, s.end, s.origin, report.project.id],
        )?;
    }
    let label = if report.project.name.is_empty() { report.project.id.clone() } else { report.project.name.clone() };
    conn.execute(
        "INSERT INTO report_log (workspace, project, status) VALUES (?1, ?2, ?3)",
        params![report.workspace, label, status],
    )?;
    Ok(report.segments.len())
}

/// Reads every `*.json` file waiting in the inbox folder.
pub fn import_all(conn: &Connection) -> Result<usize, Box<dyn Error>> {
    let inbox = db::data_dir().join("inbox");
    let done = inbox.join("done");
    std::fs::create_dir_all(&done)?;

    let key = integrity::load_key(&db::data_dir());
    let mut total = 0;
    for entry in std::fs::read_dir(&inbox)? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let text = std::fs::read_to_string(&path)?;
        // A broken file must not stop the others, so skip it.
        if let Ok(n) = import_json(conn, &text, &key) {
            total += n;
            if let Some(name) = path.file_name() {
                std::fs::rename(&path, done.join(name))?;
            }
        }
    }
    Ok(total)
}

/// Lines flagged (pasted or suspect) inside one folder, e.g. "001-add-two-numbers".
pub fn flagged_lines_in(conn: &Connection, folder: &str) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COALESCE(SUM(end_line - start_line + 1), 0) FROM code_flags
         WHERE origin IN ('pasted', 'suspect') AND (path LIKE ?1 OR path LIKE ?2)",
        params![format!("{folder}/%"), format!("%/{folder}/%")],
        |r| r.get(0),
    )
}

/// How many received reports were genuine, modified or unsigned: (genuine, modified, unsigned).
pub fn integrity_counts(conn: &Connection) -> rusqlite::Result<(i64, i64, i64)> {
    let count = |status: &str| -> rusqlite::Result<i64> {
        conn.query_row("SELECT COUNT(*) FROM report_log WHERE status = ?1", params![status], |r| r.get(0))
    };
    Ok((count("genuine")?, count("modified")?, count("unsigned")?))
}

/// Total lines (typed, flagged) across all workspaces.
pub fn totals(conn: &Connection) -> rusqlite::Result<(i64, i64)> {
    conn.query_row(
        "SELECT COALESCE(SUM(CASE WHEN origin = 'typed' THEN end_line - start_line + 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN origin != 'typed' THEN end_line - start_line + 1 ELSE 0 END), 0)
         FROM code_flags",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 32] = [9u8; 32];

    const SAMPLE: &str = r#"{
        "workspace": "molina-practice",
        "segments": [
            {"path": "001-add/main.py", "start": 1, "end": 4, "origin": "typed"},
            {"path": "001-add/main.py", "start": 5, "end": 9, "origin": "pasted"},
            {"path": "001-add/main.py", "start": 10, "end": 10, "origin": "weird"}
        ]
    }"#;

    #[test]
    fn imports_and_counts() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        import_json(&conn, SAMPLE, &KEY).unwrap();
        assert_eq!(totals(&conn).unwrap(), (4, 5)); // "weird" is ignored
        assert_eq!(flagged_lines_in(&conn, "001-add").unwrap(), 5);
    }

    #[test]
    fn second_report_replaces_first() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        import_json(&conn, SAMPLE, &KEY).unwrap();
        import_json(&conn, r#"{"workspace":"molina-practice","segments":[]}"#, &KEY).unwrap();
        assert_eq!(totals(&conn).unwrap(), (0, 0));
    }

    #[test]
    fn accepts_the_extension_report_shape() {
        // Same fields the VS Code extension writes (extra fields are ignored).
        let json = r#"{"version":1,"workspace":"molina-practice","commitMarkers":2,
            "segments":[{"path":"001-add-two-numbers/main.rs","start":1,"end":6,"origin":"suspect"}]}"#;
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        assert_eq!(import_json(&conn, json, &KEY).unwrap(), 1);
        assert_eq!(flagged_lines_in(&conn, "001-add-two-numbers").unwrap(), 6);
    }

    #[test]
    fn signed_reports_are_genuine_and_edits_are_flagged() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        let report = serde_json::json!({"workspace":"w","project":{"id":"p1","name":"Todo app"},"segments":[{"path":"a.py","start":1,"end":2,"origin":"typed"}]});
        let sealed = integrity::seal(report, &KEY, "2026-12-01", "");
        import_json(&conn, &sealed.to_string(), &KEY).unwrap();
        assert_eq!(integrity_counts(&conn).unwrap(), (1, 0, 0));

        // Someone edits the report to claim more typed lines.
        let mut edited = sealed.clone();
        edited["segments"][0]["end"] = serde_json::json!(200);
        import_json(&conn, &edited.to_string(), &KEY).unwrap();
        import_json(&conn, SAMPLE, &KEY).unwrap();
        assert_eq!(integrity_counts(&conn).unwrap(), (1, 1, 1));
    }

    #[test]
    fn projects_do_not_overwrite_each_other() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        let make = |id: &str, end: i64| serde_json::json!({"workspace":"w","project":{"id":id,"name":id},"segments":[{"path":"a.py","start":1,"end":end,"origin":"typed"}]}).to_string();
        import_json(&conn, &make("one", 5), &KEY).unwrap();
        import_json(&conn, &make("two", 3), &KEY).unwrap();
        assert_eq!(totals(&conn).unwrap(), (8, 0));
    }
}
