//! calendar.rs - events for the Calendar page.
//!
//! One list of events comes from five places:
//!   - events you add in Molina ("task", "study", "review", "event")
//!   - events imported from a linked calendar ("imported")
//!   - your finished study sessions (shown as "study")
//!   - practice projects you were given ("task")
//!   - review results ("review")
//! Linking Google or Outlook works through their ICS link (see ics.rs).

use crate::{dates, ics};
use rusqlite::{params, Connection, Result};

/// One thing on the calendar.
#[derive(Debug, Clone)]
pub struct Event {
    /// Database id, or 0 for items made from other data (sessions, projects).
    pub id: i64,
    pub title: String,
    pub day: String,
    pub start: String,
    pub end: String,
    /// "task", "study", "review", "event" or "imported".
    pub kind: String,
    pub notes: String,
    /// "todo", "doing" or "done" for your own events ("" for the rest).
    pub status: String,
}

/// A linked calendar.
#[derive(Debug, Clone)]
pub struct Calendar {
    pub id: i64,
    pub name: String,
    pub url: String,
    pub last_sync: Option<String>,
    pub events: i64,
}

/// Adds an event you create yourself.
pub fn add_event(conn: &Connection, title: &str, day: &str, start: &str, end: &str, kind: &str, notes: &str) -> Result<i64> {
    conn.execute(
        "INSERT INTO events (title, day, start, end, kind, notes) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![title, day, start, end, kind, notes],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Changes the status of one of your events ("todo", "doing" or "done").
pub fn set_status(conn: &Connection, id: i64, status: &str) -> Result<()> {
    conn.execute("UPDATE events SET status = ?1 WHERE id = ?2 AND calendar_id IS NULL", params![status, id])?;
    Ok(())
}

/// Your own events and tasks for the board (newest dates first), any day.
pub fn board(conn: &Connection) -> Result<Vec<Event>> {
    let mut stmt = conn.prepare("SELECT id, title, day, start, end, kind, notes, status FROM events WHERE calendar_id IS NULL ORDER BY day DESC, start LIMIT 200")?;
    let rows = stmt.query_map([], |r| {
        Ok(Event { id: r.get(0)?, title: r.get(1)?, day: r.get(2)?, start: r.get(3)?, end: r.get(4)?, kind: r.get(5)?, notes: r.get(6)?, status: r.get(7)? })
    })?;
    rows.collect()
}

/// Deletes one of your events.
pub fn delete_event(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM events WHERE id = ?1 AND calendar_id IS NULL", params![id])?;
    Ok(())
}

/// Links a calendar (by its ICS link, or an empty link for a file import).
pub fn add_calendar(conn: &Connection, name: &str, url: &str) -> Result<i64> {
    conn.execute("INSERT INTO calendars (name, url) VALUES (?1, ?2)", params![name, url])?;
    Ok(conn.last_insert_rowid())
}

/// Removes a calendar and all its imported events.
pub fn remove_calendar(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM events WHERE calendar_id = ?1", params![id])?;
    conn.execute("DELETE FROM calendars WHERE id = ?1", params![id])?;
    Ok(())
}

/// All linked calendars.
pub fn calendars(conn: &Connection) -> Result<Vec<Calendar>> {
    let mut stmt = conn.prepare(
        "SELECT c.id, c.name, c.url, c.last_sync, (SELECT COUNT(*) FROM events e WHERE e.calendar_id = c.id)
         FROM calendars c ORDER BY c.id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Calendar { id: r.get(0)?, name: r.get(1)?, url: r.get(2)?, last_sync: r.get(3)?, events: r.get(4)? })
    })?;
    rows.collect()
}

/// Replaces the events of a calendar with freshly read ones. Returns how many were saved.
pub fn replace_calendar_events(conn: &Connection, calendar_id: i64, events: &[ics::IcsEvent]) -> Result<usize> {
    let today: String = conn.query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))?;
    // Repeating events are expanded one year ahead.
    let horizon = dates::add_days(&today, 365).unwrap_or_else(|| today.clone());

    conn.execute("DELETE FROM events WHERE calendar_id = ?1", params![calendar_id])?;
    let mut saved = 0;
    for ev in events {
        for day in ics::occurrences(ev, &horizon) {
            // Times ending in Z are UTC: ask SQLite to convert them to your local time.
            let (day, start, end) = if ev.utc && !ev.start.is_empty() {
                let local: String = conn.query_row(
                    "SELECT datetime(?1 || ' ' || ?2 || ':00', 'localtime')",
                    params![ev.day, ev.start],
                    |r| r.get(0),
                )?;
                let shift = dates::day_number(&local[..10]).unwrap_or(0) - dates::day_number(&ev.day).unwrap_or(0);
                let moved = dates::add_days(&day, shift).unwrap_or(day);
                let end_local = if ev.end.is_empty() {
                    String::new()
                } else {
                    let e: String = conn.query_row(
                        "SELECT strftime('%H:%M', datetime(?1 || ' ' || ?2 || ':00', 'localtime'))",
                        params![ev.day, ev.end],
                        |r| r.get(0),
                    )?;
                    e
                };
                (moved, local[11..16].to_string(), end_local)
            } else {
                (day, ev.start.clone(), ev.end.clone())
            };
            conn.execute(
                "INSERT INTO events (calendar_id, title, day, start, end, kind) VALUES (?1, ?2, ?3, ?4, ?5, 'imported')",
                params![calendar_id, ev.title, day, start, end],
            )?;
            saved += 1;
        }
    }
    conn.execute("UPDATE calendars SET last_sync = datetime('now', 'localtime') WHERE id = ?1", params![calendar_id])?;
    Ok(saved)
}

/// Downloads a calendar link. Run this in a background thread.
/// "webcal://" links are the same as "https://" ones. Only http(s) is allowed,
/// the download is limited to 5 MB and 25 seconds.
pub fn fetch(url: &str) -> Result<String, String> {
    use std::io::Read;
    let url = url.trim().replacen("webcal://", "https://", 1);
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("The link must start with https:// or webcal://".to_string());
    }
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(25)).build();
    let response = agent.get(&url).call().map_err(|_| "Could not download the calendar. Check the link.".to_string())?;
    let mut text = String::new();
    response.into_reader().take(5_000_000).read_to_string(&mut text).map_err(|_| "The calendar could not be read.".to_string())?;
    if !text.contains("BEGIN:VCALENDAR") {
        return Err("That link did not return a calendar file (.ics).".to_string());
    }
    Ok(text)
}

/// Every event from `from` to `to` (inclusive dates), sorted by day and time.
pub fn events_between(conn: &Connection, from: &str, to: &str) -> Result<Vec<Event>> {
    let mut all: Vec<Event> = Vec::new();

    // Events in the events table (yours and imported).
    let mut stmt = conn.prepare("SELECT id, title, day, start, end, kind, notes, status FROM events WHERE day BETWEEN ?1 AND ?2")?;
    let rows = stmt.query_map(params![from, to], |r| {
        Ok(Event { id: r.get(0)?, title: r.get(1)?, day: r.get(2)?, start: r.get(3)?, end: r.get(4)?, kind: r.get(5)?, notes: r.get(6)?, status: r.get(7)? })
    })?;
    for row in rows {
        all.push(row?);
    }

    // Finished study sessions.
    let mut stmt = conn.prepare(
        "SELECT src.title, date(s.started, 'localtime'), strftime('%H:%M', s.started, 'localtime'),
                strftime('%H:%M', s.ended, 'localtime'), (strftime('%s', s.ended) - strftime('%s', s.started)) / 60
         FROM sessions s JOIN sources src ON src.id = s.source_id
         WHERE s.ended IS NOT NULL AND date(s.started, 'localtime') BETWEEN ?1 AND ?2",
    )?;
    let rows = stmt.query_map(params![from, to], |r| {
        let minutes: i64 = r.get(4)?;
        Ok(Event {
            id: 0,
            title: format!("Studied {}", r.get::<_, String>(0)?),
            day: r.get(1)?,
            start: r.get(2)?,
            end: r.get(3)?,
            kind: "study".to_string(),
            notes: format!("{minutes} min"),
            status: String::new(),
        })
    })?;
    for row in rows {
        all.push(row?);
    }

    // Practice projects (shown on the day they were given).
    let mut stmt = conn.prepare(
        "SELECT title, date(created_at, 'localtime'), topic FROM assignments
         WHERE date(created_at, 'localtime') BETWEEN ?1 AND ?2",
    )?;
    let rows = stmt.query_map(params![from, to], |r| {
        Ok(Event { id: 0, title: format!("Project: {}", r.get::<_, String>(0)?), day: r.get(1)?, start: String::new(), end: String::new(), kind: "task".to_string(), notes: r.get(2)?, status: String::new() })
    })?;
    for row in rows {
        all.push(row?);
    }

    // Review results.
    let mut stmt = conn.prepare(
        "SELECT a.title, r.passed, date(r.created_at, 'localtime'), strftime('%H:%M', r.created_at, 'localtime')
         FROM reviews r JOIN assignments a ON a.id = r.assignment_id
         WHERE date(r.created_at, 'localtime') BETWEEN ?1 AND ?2",
    )?;
    let rows = stmt.query_map(params![from, to], |r| {
        let passed: i64 = r.get(1)?;
        Ok(Event {
            id: 0,
            title: format!("Review {}: {}", if passed == 1 { "passed" } else { "needs work" }, r.get::<_, String>(0)?),
            day: r.get(2)?,
            start: r.get(3)?,
            end: String::new(),
            kind: "review".to_string(),
            notes: String::new(),
            status: String::new(),
        })
    })?;
    for row in rows {
        all.push(row?);
    }

    all.sort_by(|a, b| a.day.cmp(&b.day).then(a.start.cmp(&b.start)).then(a.title.cmp(&b.title)));
    Ok(all)
}

/// The next events from `from` on, for the dashboard.
pub fn upcoming(conn: &Connection, from: &str, limit: usize) -> Result<Vec<Event>> {
    let to = dates::add_days(from, 60).unwrap_or_else(|| from.to_string());
    let mut events = events_between(conn, from, &to)?;
    events.retain(|e| e.kind != "study" && e.kind != "review");
    events.truncate(limit);
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        conn
    }

    #[test]
    fn your_events_are_sorted() {
        let conn = setup();
        add_event(&conn, "B", "2026-12-01", "10:00", "11:00", "task", "").unwrap();
        add_event(&conn, "A", "2026-12-01", "09:00", "", "event", "").unwrap();
        add_event(&conn, "Out of range", "2027-01-01", "", "", "task", "").unwrap();
        let events = events_between(&conn, "2026-12-01", "2026-12-31").unwrap();
        assert_eq!(events.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), vec!["A", "B"]);
    }

    #[test]
    fn statuses_move_between_columns() {
        let conn = setup();
        let id = add_event(&conn, "Write notes", "2026-12-01", "", "", "task", "").unwrap();
        assert_eq!(board(&conn).unwrap()[0].status, "");
        set_status(&conn, id, "doing").unwrap();
        assert_eq!(board(&conn).unwrap()[0].status, "doing");
        let imported = add_calendar(&conn, "x", "").unwrap();
        replace_calendar_events(&conn, imported, &ics::parse("BEGIN:VEVENT\nSUMMARY:Class\nDTSTART:20261201T090000\nEND:VEVENT\n")).unwrap();
        assert_eq!(board(&conn).unwrap().len(), 1); // imported events are not on the board
    }

    #[test]
    fn imported_events_are_replaced_on_sync() {
        let conn = setup();
        let id = add_calendar(&conn, "School", "https://example.com/a.ics").unwrap();
        let text = "BEGIN:VEVENT\nSUMMARY:Class\nDTSTART:20261201T090000\nDTEND:20261201T100000\nEND:VEVENT\n";
        let events = ics::parse(text);
        assert_eq!(replace_calendar_events(&conn, id, &events).unwrap(), 1);
        assert_eq!(replace_calendar_events(&conn, id, &events).unwrap(), 1);
        assert_eq!(events_between(&conn, "2026-12-01", "2026-12-01").unwrap().len(), 1);
        assert_eq!(calendars(&conn).unwrap()[0].events, 1);
        remove_calendar(&conn, id).unwrap();
        assert!(events_between(&conn, "2026-12-01", "2026-12-01").unwrap().is_empty());
    }

    #[test]
    fn sessions_projects_and_reviews_show_up() {
        let conn = setup();
        let sid = crate::sources::add(&conn, "Rust Book", "x", Some("Rust")).unwrap();
        let day: String = conn.query_row("SELECT date('now', 'localtime')", [], |r| r.get(0)).unwrap();
        crate::sessions::add_finished(&conn, sid, &format!("{day} 08:00:00"), &format!("{day} 08:30:00")).unwrap();
        let a = crate::assignments::generate(&conn, sid).unwrap();
        crate::assignments::record_review(&conn, a, true, "ok").unwrap();
        let events = events_between(&conn, &day, &day).unwrap();
        let kinds: Vec<&str> = events.iter().map(|e| e.kind.as_str()).collect();
        assert!(kinds.contains(&"task") && kinds.contains(&"review"));
        // The session appears on its local date (may differ from UTC by a day).
        let wide = events_between(&conn, &dates::add_days(&day, -1).unwrap(), &dates::add_days(&day, 1).unwrap()).unwrap();
        assert!(wide.iter().any(|e| e.kind == "study"));
    }

    #[test]
    fn rejects_bad_links() {
        assert!(fetch("ftp://x").is_err());
        assert!(fetch("just text").is_err());
    }
}
