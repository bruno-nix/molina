//! reports.rs - builds the Excel and PDF reports.
//!
//! Excel: one workbook with several sheets (summary, sessions, sources,
//! assignments, weak topics, code check).
//! PDF: a short readable summary.

use crate::{assignments, db, inbox, integrity, pdf, sessions, settings};
use serde_json::{json, Value};
use rust_xlsxwriter::{Format, Workbook, Worksheet};
use rusqlite::Connection;
use std::error::Error;
use std::path::Path;

/// Writes a header row in bold.
fn header(sheet: &mut Worksheet, titles: &[&str]) -> Result<(), Box<dyn Error>> {
    let bold = Format::new().set_bold();
    for (col, title) in titles.iter().enumerate() {
        sheet.write_with_format(0, col as u16, *title, &bold)?;
        sheet.set_column_width(col as u16, 24)?;
    }
    Ok(())
}

/// Creates the Excel report at `path`.
pub fn excel(conn: &Connection, path: &Path) -> Result<(), Box<dyn Error>> {
    let mut book = Workbook::new();

    // --- Summary ---
    {
        let sheet = book.add_worksheet();
        sheet.set_name("Summary")?;
        header(sheet, &["What", "Value"])?;
        let all = assignments::list(conn)?;
        let passed = all.iter().filter(|a| a.last_passed == Some(true)).count();
        let failed = all.iter().filter(|a| a.last_passed == Some(false)).count();
        let (typed, flagged) = inbox::totals(conn)?;
        let rows: Vec<(&str, f64)> = vec![
            ("Current streak (days)", sessions::current_streak(conn)? as f64),
            ("Minutes studied today", sessions::minutes_today(conn)? as f64),
            ("Assignments passed", passed as f64),
            ("Assignments failed", failed as f64),
            ("Lines typed (VS Code)", typed as f64),
            ("Lines pasted or suspect", flagged as f64),
        ];
        for (i, (label, value)) in rows.iter().enumerate() {
            sheet.write(i as u32 + 1, 0, *label)?;
            sheet.write(i as u32 + 1, 1, *value)?;
        }
    }

    // --- Sessions ---
    {
        let sheet = book.add_worksheet();
        sheet.set_name("Sessions")?;
        header(sheet, &["Date", "Source", "Minutes"])?;
        let mut stmt = conn.prepare(
            "SELECT date(s.started, 'localtime'), src.title,
                    (strftime('%s', s.ended) - strftime('%s', s.started)) / 60.0
             FROM sessions s JOIN sources src ON src.id = s.source_id
             WHERE s.ended IS NOT NULL ORDER BY s.started DESC",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?)))?;
        for (i, row) in rows.enumerate() {
            let (date, title, minutes) = row?;
            sheet.write(i as u32 + 1, 0, date)?;
            sheet.write(i as u32 + 1, 1, title)?;
            sheet.write(i as u32 + 1, 2, (minutes * 10.0).round() / 10.0)?;
        }
    }

    // --- Sources ---
    {
        let sheet = book.add_worksheet();
        sheet.set_name("Sources")?;
        header(sheet, &["Title", "Kind", "Language", "Where you stopped", "Total minutes"])?;
        let mut stmt = conn.prepare(
            "SELECT s.title, s.kind, COALESCE(s.language, ''), COALESCE(p.position, 'Not started'),
                    COALESCE((SELECT SUM(strftime('%s', e.ended) - strftime('%s', e.started))
                              FROM sessions e WHERE e.source_id = s.id AND e.ended IS NOT NULL), 0) / 60.0
             FROM sources s LEFT JOIN progress p ON p.source_id = s.id ORDER BY s.id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
                r.get::<_, String>(3)?, r.get::<_, f64>(4)?))
        })?;
        for (i, row) in rows.enumerate() {
            let (a, b, c, d, e) = row?;
            let r = i as u32 + 1;
            sheet.write(r, 0, a)?;
            sheet.write(r, 1, b)?;
            sheet.write(r, 2, c)?;
            sheet.write(r, 3, d)?;
            sheet.write(r, 4, (e * 10.0).round() / 10.0)?;
        }
    }

    // --- Assignments ---
    {
        let sheet = book.add_worksheet();
        sheet.set_name("Assignments")?;
        header(sheet, &["Title", "Topic", "Folder", "Latest result"])?;
        for (i, a) in assignments::list(conn)?.iter().enumerate() {
            let status = match a.last_passed {
                Some(true) => "Passed",
                Some(false) => "Failed",
                None => "Not reviewed",
            };
            let r = i as u32 + 1;
            sheet.write(r, 0, a.title.as_str())?;
            sheet.write(r, 1, a.topic.as_str())?;
            sheet.write(r, 2, a.folder.as_str())?;
            sheet.write(r, 3, status)?;
        }
    }

    // --- Weak topics ---
    {
        let sheet = book.add_worksheet();
        sheet.set_name("Weak topics")?;
        header(sheet, &["Topic", "Failures", "Passes", "Advice"])?;
        for (i, (topic, fails, passes)) in assignments::weak_topics(conn)?.iter().enumerate() {
            let r = i as u32 + 1;
            sheet.write(r, 0, topic.as_str())?;
            sheet.write(r, 1, *fails as f64)?;
            sheet.write(r, 2, *passes as f64)?;
            sheet.write(r, 3, "Study this topic again, then retry a project.")?;
        }
    }

    // --- Code check (from the VS Code extension) ---
    {
        let sheet = book.add_worksheet();
        sheet.set_name("Code check")?;
        header(sheet, &["File", "From line", "To line", "Origin"])?;
        let mut stmt = conn.prepare(
            "SELECT path, start_line, end_line, origin FROM code_flags ORDER BY path, start_line",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?))
        })?;
        for (i, row) in rows.enumerate() {
            let (path, s, e, o) = row?;
            let r = i as u32 + 1;
            sheet.write(r, 0, path)?;
            sheet.write(r, 1, s as f64)?;
            sheet.write(r, 2, e as f64)?;
            sheet.write(r, 3, o)?;
        }
    }

    // --- Integrity (were the reports from the extension edited?) ---
    {
        let sheet = book.add_worksheet();
        sheet.set_name("Integrity")?;
        header(sheet, &["Workspace", "Project", "Status", "Received"])?;
        let mut stmt = conn.prepare("SELECT workspace, project, status, received_at FROM report_log ORDER BY id DESC LIMIT 500")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?;
        for (i, row) in rows.enumerate() {
            let (w, p, st, at) = row?;
            let r = i as u32 + 1;
            sheet.write(r, 0, w)?;
            sheet.write(r, 1, p)?;
            sheet.write(r, 2, if st == "modified" { "MANIPULATED".to_string() } else { st })?;
            sheet.write(r, 3, at)?;
        }
    }

    book.save(path)?;
    Ok(())
}

/// The full report as data (this is what gets sealed and exported).
pub fn build_json(conn: &Connection) -> Result<Value, Box<dyn Error>> {
    let mut sources = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT s.title, s.kind, COALESCE(s.language, ''), COALESCE(p.position, ''),
                COALESCE((SELECT SUM(strftime('%s', e.ended) - strftime('%s', e.started))
                          FROM sessions e WHERE e.source_id = s.id AND e.ended IS NOT NULL), 0) / 60
         FROM sources s LEFT JOIN progress p ON p.source_id = s.id ORDER BY s.id",
    )?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?)))? {
        let (title, kind, language, position, minutes) = row?;
        sources.push(json!({ "title": title, "kind": kind, "language": language, "position": position, "minutes": minutes }));
    }

    let mut sessions_list = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT date(s.started, 'localtime'), src.title, (strftime('%s', s.ended) - strftime('%s', s.started)) / 60
         FROM sessions s JOIN sources src ON src.id = s.source_id WHERE s.ended IS NOT NULL ORDER BY s.started DESC LIMIT 500",
    )?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))? {
        let (date, source, minutes) = row?;
        sessions_list.push(json!({ "date": date, "source": source, "minutes": minutes }));
    }

    let assignment_list: Vec<Value> = assignments::list(conn)?
        .iter()
        .map(|a| json!({ "title": a.title, "topic": a.topic, "folder": a.folder, "result": match a.last_passed { Some(true) => "passed", Some(false) => "failed", None => "not reviewed" } }))
        .collect();
    let weak: Vec<Value> = assignments::weak_topics(conn)?.iter().map(|(t, f, p)| json!({ "topic": t, "failed": f, "passed": p })).collect();

    let (typed, flagged) = inbox::totals(conn)?;
    let (genuine, modified, unsigned) = inbox::integrity_counts(conn)?;
    let mut projects = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT workspace, project,
                SUM(CASE WHEN origin = 'typed' THEN end_line - start_line + 1 ELSE 0 END),
                SUM(CASE WHEN origin != 'typed' THEN end_line - start_line + 1 ELSE 0 END)
         FROM code_flags GROUP BY workspace, project",
    )?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)))? {
        let (workspace, project, t, f) = row?;
        projects.push(json!({ "workspace": workspace, "project": project, "typed": t, "flagged": f }));
    }

    Ok(json!({
        "kind": "molina-report",
        "version": 2,
        "user": settings::github_user(conn),
        "streak": sessions::current_streak(conn)?,
        "minutesToday": sessions::minutes_today(conn)?,
        "sources": sources,
        "sessions": sessions_list,
        "assignments": assignment_list,
        "weakTopics": weak,
        "codeCheck": { "typed": typed, "flagged": flagged, "projects": projects },
        "integrity_of_received_reports": { "genuine": genuine, "modified": modified, "unsigned": unsigned },
    }))
}

/// Seals the report (fingerprint + signature + link to the previous report) and remembers its hash.
fn sealed_report(conn: &Connection) -> Result<Value, Box<dyn Error>> {
    let key = integrity::load_key(&db::data_dir());
    let previous = settings::get(conn, "last_report_hash")?.unwrap_or_default();
    let created: String = conn.query_row("SELECT datetime('now', 'localtime')", [], |r| r.get(0))?;
    let sealed = integrity::seal(build_json(conn)?, &key, &created, &previous);
    settings::set(conn, "last_report_hash", &integrity::report_hash(&sealed))?;
    Ok(sealed)
}

/// Writes the signed JSON report.
pub fn export_json(conn: &Connection, path: &Path) -> Result<(), Box<dyn Error>> {
    std::fs::write(path, serde_json::to_string_pretty(&sealed_report(conn)?)?)?;
    Ok(())
}

/// Quotes text for SQL.
fn q(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Writes a signed SQL file: tables and rows you can load into any SQLite database.
pub fn export_sql(conn: &Connection, path: &Path) -> Result<(), Box<dyn Error>> {
    let key = integrity::load_key(&db::data_dir());
    let report = build_json(conn)?;
    let mut sql = String::from("-- Molina report (SQL). Load it with: sqlite3 report.db < this-file.sql\n-- Any edit to this file breaks the signature on the last line.\n");
    sql.push_str(&format!("-- created: {}\n", conn.query_row("SELECT datetime('now', 'localtime')", [], |r| r.get::<_, String>(0))?));
    sql.push_str("CREATE TABLE sources (title TEXT, kind TEXT, language TEXT, position TEXT, minutes INTEGER);\n");
    sql.push_str("CREATE TABLE sessions (day TEXT, source TEXT, minutes INTEGER);\n");
    sql.push_str("CREATE TABLE assignments (title TEXT, topic TEXT, folder TEXT, result TEXT);\n");
    sql.push_str("CREATE TABLE code_check (workspace TEXT, project TEXT, typed INTEGER, flagged INTEGER);\n");
    for s in report["sources"].as_array().unwrap_or(&vec![]) {
        sql.push_str(&format!("INSERT INTO sources VALUES ({}, {}, {}, {}, {});\n", q(s["title"].as_str().unwrap_or("")), q(s["kind"].as_str().unwrap_or("")), q(s["language"].as_str().unwrap_or("")), q(s["position"].as_str().unwrap_or("")), s["minutes"].as_i64().unwrap_or(0)));
    }
    for s in report["sessions"].as_array().unwrap_or(&vec![]) {
        sql.push_str(&format!("INSERT INTO sessions VALUES ({}, {}, {});\n", q(s["date"].as_str().unwrap_or("")), q(s["source"].as_str().unwrap_or("")), s["minutes"].as_i64().unwrap_or(0)));
    }
    for a in report["assignments"].as_array().unwrap_or(&vec![]) {
        sql.push_str(&format!("INSERT INTO assignments VALUES ({}, {}, {}, {});\n", q(a["title"].as_str().unwrap_or("")), q(a["topic"].as_str().unwrap_or("")), q(a["folder"].as_str().unwrap_or("")), q(a["result"].as_str().unwrap_or(""))));
    }
    for p in report["codeCheck"]["projects"].as_array().unwrap_or(&vec![]) {
        sql.push_str(&format!("INSERT INTO code_check VALUES ({}, {}, {}, {});\n", q(p["workspace"].as_str().unwrap_or("")), q(p["project"].as_str().unwrap_or("")), p["typed"].as_i64().unwrap_or(0), p["flagged"].as_i64().unwrap_or(0)));
    }
    std::fs::write(path, integrity::sign_text(sql.trim_end(), &key))?;
    Ok(())
}

/// Checks a report file made by Molina (.json or .sql). Returns a verdict and a plain sentence.
pub fn verify_file(path: &Path) -> (integrity::Verdict, String) {
    let key = integrity::load_key(&db::data_dir());
    let Ok(text) = std::fs::read_to_string(path) else {
        return (integrity::Verdict::Unsigned, "Could not read that file.".to_string());
    };
    let verdict = if path.extension().and_then(|e| e.to_str()) == Some("sql") {
        integrity::verify_text(&text, &key)
    } else {
        match serde_json::from_str::<Value>(&text) {
            Ok(value) => integrity::verify(&value, &key),
            Err(_) => return (integrity::Verdict::Unsigned, "That file is not a Molina JSON or SQL report.".to_string()),
        }
    };
    let message = match verdict {
        integrity::Verdict::Genuine => "GENUINE: this report is exactly as Molina made it.",
        integrity::Verdict::Modified => "MODIFIED: this report was changed after Molina made it. Do not trust it.",
        integrity::Verdict::Unsigned => "UNSIGNED: this file has no Molina signature.",
    };
    (verdict, message.to_string())
}

/// Creates the PDF report at `path`, plus a signed JSON copy next to it.
/// The PDF shows the report's fingerprint; the JSON copy proves it.
pub fn pdf_report(conn: &Connection, path: &Path) -> Result<(), Box<dyn Error>> {
    let sealed = sealed_report(conn)?;
    let hash = integrity::report_hash(&sealed);
    let mut lines: Vec<String> = vec![
        "Molina study report".to_string(),
        String::new(),
        format!("Date: {}", sessions::today(conn)?),
        format!("Current streak: {} days", sessions::current_streak(conn)?),
        format!("Minutes studied today: {}", sessions::minutes_today(conn)?),
        String::new(),
        "Sources".to_string(),
    ];

    for s in sealed["sources"].as_array().unwrap_or(&vec![]) {
        lines.push(format!(
            "- {} | stopped at: {} | {} min",
            s["title"].as_str().unwrap_or(""),
            if s["position"].as_str().unwrap_or("").is_empty() { "not started" } else { s["position"].as_str().unwrap_or("") },
            s["minutes"].as_i64().unwrap_or(0)
        ));
    }

    lines.push(String::new());
    lines.push("Topics to review".to_string());
    let weak = sealed["weakTopics"].as_array().cloned().unwrap_or_default();
    if weak.is_empty() {
        lines.push("- None yet. Keep going!".to_string());
    }
    for w in &weak {
        lines.push(format!("- {}: {} failed, {} passed", w["topic"].as_str().unwrap_or(""), w["failed"], w["passed"]));
    }

    // Authorship and integrity of the reports received from VS Code.
    lines.push(String::new());
    lines.push("Code authorship (from the VS Code extension)".to_string());
    let (typed, flagged) = (sealed["codeCheck"]["typed"].as_i64().unwrap_or(0), sealed["codeCheck"]["flagged"].as_i64().unwrap_or(0));
    lines.push(format!("- {typed} lines typed by hand, {flagged} lines pasted or inserted at once"));
    for p in sealed["codeCheck"]["projects"].as_array().unwrap_or(&vec![]) {
        lines.push(format!("  * {}: {} typed, {} flagged", p["project"].as_str().unwrap_or("(project)"), p["typed"], p["flagged"]));
    }
    let (genuine, modified, unsigned) = inbox::integrity_counts(conn)?;
    lines.push(format!("- Reports received: {genuine} genuine, {unsigned} unsigned, {modified} modified"));
    if modified > 0 {
        lines.push("!! WARNING: SOME REPORTS FROM THE EXTENSION WERE MANIPULATED. Their numbers cannot be trusted.".to_string());
    }

    lines.push(String::new());
    lines.push("Integrity".to_string());
    lines.push(format!("Report ID (SHA-256): {}", &hash[..32.min(hash.len())]));
    lines.push(format!("Signed with HMAC-SHA256. Created: {}", sealed["created"].as_str().unwrap_or("")));
    let prev = sealed["previous"].as_str().unwrap_or("");
    lines.push(format!("Previous report: {}", if prev.is_empty() { "none (first report)".to_string() } else { prev[..16.min(prev.len())].to_string() }));
    lines.push("To verify: open the .json file saved next to this PDF in Molina > Reports > Verify.".to_string());
    lines.push("The Report ID above must match the integrity hash inside that file.".to_string());

    // Keep each line short enough to fit the page.
    let lines: Vec<String> = lines.into_iter().map(|l| l.chars().take(95).collect()).collect();
    std::fs::write(path, pdf::simple_pdf(&lines))?;
    std::fs::write(path.with_extension("json"), serde_json::to_string_pretty(&sealed)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_both_reports() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        let sid = crate::sources::add(&conn, "Rust Book", "Rust Book", Some("Rust")).unwrap();
        crate::sessions::add_finished(&conn, sid, "2026-11-27 10:00:00", "2026-11-27 10:45:00").unwrap();
        let a = crate::assignments::generate(&conn, sid).unwrap();
        crate::assignments::record_review(&conn, a, false, "x").unwrap();

        let dir = std::env::temp_dir();
        let x = dir.join("molina-test.xlsx");
        let p = dir.join("molina-test.pdf");
        excel(&conn, &x).unwrap();
        pdf_report(&conn, &p).unwrap();
        // The PDF comes with a signed JSON copy that verifies, and fails after an edit.
        let json_path = p.with_extension("json");
        assert_eq!(verify_file(&json_path).0, integrity::Verdict::Genuine);
        let edited = std::fs::read_to_string(&json_path).unwrap().replace("\"minutesToday\": 0", "\"minutesToday\": 999");
        let edited_path = dir.join("molina-test-edited.json");
        std::fs::write(&edited_path, edited).unwrap();
        assert_eq!(verify_file(&edited_path).0, integrity::Verdict::Modified);
        // SQL export verifies too.
        let sql_path = dir.join("molina-test.sql");
        export_sql(&conn, &sql_path).unwrap();
        assert_eq!(verify_file(&sql_path).0, integrity::Verdict::Genuine);
        std::fs::write(&sql_path, std::fs::read_to_string(&sql_path).unwrap().replace("Rust Book", "Hacked Book")).unwrap();
        assert_eq!(verify_file(&sql_path).0, integrity::Verdict::Modified);
        assert!(std::fs::metadata(&x).unwrap().len() > 1000);
        assert!(std::fs::read(&p).unwrap().starts_with(b"%PDF"));
    }
}
