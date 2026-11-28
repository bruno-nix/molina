//! reports.rs - builds the Excel and PDF reports.
//!
//! Excel: one workbook with several sheets (summary, sessions, sources,
//! assignments, weak topics, code check).
//! PDF: a short readable summary.

use crate::{assignments, inbox, pdf, sessions};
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

    book.save(path)?;
    Ok(())
}

/// Creates the PDF report at `path`.
pub fn pdf_report(conn: &Connection, path: &Path) -> Result<(), Box<dyn Error>> {
    let mut lines: Vec<String> = vec![
        "Molina study report".to_string(),
        String::new(),
        format!("Date: {}", sessions::today(conn)?),
        format!("Current streak: {} days", sessions::current_streak(conn)?),
        format!("Minutes studied today: {}", sessions::minutes_today(conn)?),
        String::new(),
        "Sources".to_string(),
    ];

    let mut stmt = conn.prepare(
        "SELECT s.title, COALESCE(p.position, 'Not started'),
                COALESCE((SELECT SUM(strftime('%s', e.ended) - strftime('%s', e.started))
                          FROM sessions e WHERE e.source_id = s.id AND e.ended IS NOT NULL), 0) / 60
         FROM sources s LEFT JOIN progress p ON p.source_id = s.id ORDER BY s.id",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
    for row in rows {
        let (title, pos, minutes) = row?;
        lines.push(format!("- {title} | stopped at: {pos} | {minutes} min"));
    }

    lines.push(String::new());
    lines.push("Topics to review".to_string());
    let weak = assignments::weak_topics(conn)?;
    if weak.is_empty() {
        lines.push("- None yet. Keep going!".to_string());
    }
    for (topic, fails, passes) in weak {
        lines.push(format!("- {topic}: {fails} failed, {passes} passed"));
    }

    // Keep each line short enough to fit the page.
    let lines: Vec<String> = lines.into_iter().map(|l| l.chars().take(95).collect()).collect();
    std::fs::write(path, pdf::simple_pdf(&lines))?;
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
        assert!(std::fs::metadata(&x).unwrap().len() > 1000);
        assert!(std::fs::read(&p).unwrap().starts_with(b"%PDF"));
    }
}
