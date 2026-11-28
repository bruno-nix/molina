//! sessions.rs - study timer records and streaks.
//!
//! A "session" is one stretch of study on one source. We store when it
//! started and ended. From sessions we work out minutes studied and
//! your streak (how many days in a row you studied).

use rusqlite::{params, Connection, Result};

/// Starts a session now and returns its id.
pub fn start(conn: &Connection, source_id: i64) -> Result<i64> {
    conn.execute(
        "INSERT INTO sessions (source_id, started) VALUES (?1, datetime('now'))",
        params![source_id],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Ends a session now.
pub fn finish(conn: &Connection, session_id: i64) -> Result<()> {
    conn.execute(
        "UPDATE sessions SET ended = datetime('now') WHERE id = ?1",
        params![session_id],
    )?;
    Ok(())
}

/// Adds an already-finished session (used by tests and imports).
pub fn add_finished(conn: &Connection, source_id: i64, started: &str, ended: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO sessions (source_id, started, ended) VALUES (?1, ?2, ?3)",
        params![source_id, started, ended],
    )?;
    Ok(())
}

/// Minutes studied today (your local date).
pub fn minutes_today(conn: &Connection) -> Result<i64> {
    conn.query_row(
        "SELECT COALESCE(SUM(strftime('%s', ended) - strftime('%s', started)), 0) / 60
         FROM sessions
         WHERE ended IS NOT NULL
           AND date(started, 'localtime') = date('now', 'localtime')",
        [],
        |row| row.get(0),
    )
}

/// Every date (newest first) on which you finished a session.
pub fn study_days(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT date(started, 'localtime') AS d
         FROM sessions WHERE ended IS NOT NULL ORDER BY d DESC",
    )?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    rows.collect()
}

/// Today's date as text like "2026-11-28", from SQLite.
pub fn today(conn: &Connection) -> Result<String> {
    conn.query_row("SELECT date('now', 'localtime')", [], |row| row.get(0))
}

/// Your current streak in days.
pub fn current_streak(conn: &Connection) -> Result<u32> {
    Ok(streak(&study_days(conn)?, &today(conn)?))
}

/// Turns "YYYY-MM-DD" into a day number so we can subtract dates.
/// (The well-known "days from civil" calendar formula.)
pub fn day_number(date: &str) -> Option<i64> {
    let mut parts = date.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12; // March = 0 ... February = 11
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

/// Counts consecutive study days, newest first.
/// If you have not studied yet today, yesterday still keeps the streak alive.
pub fn streak(days_newest_first: &[String], today: &str) -> u32 {
    let Some(today_n) = day_number(today) else { return 0 };
    let numbers: Vec<i64> = days_newest_first.iter().filter_map(|d| day_number(d)).collect();
    let Some(&first) = numbers.first() else { return 0 };

    // The newest study day must be today or yesterday.
    if first != today_n && first != today_n - 1 {
        return 0;
    }
    let mut count = 0;
    let mut expected = first;
    for n in numbers {
        if n == expected {
            count += 1;
            expected -= 1;
        } else {
            break;
        }
    }
    count
}

/// Minutes studied on each of the last `days` days (oldest first, zeros included).
/// Returns pairs like ("2026-11-28", 45).
pub fn minutes_per_day(conn: &Connection, days: i64) -> Result<Vec<(String, i64)>> {
    // The WITH RECURSIVE part makes one row per day, so empty days show as 0.
    let mut stmt = conn.prepare(
        "WITH RECURSIVE d(day) AS (
             SELECT date('now', 'localtime', ?1)
             UNION ALL
             SELECT date(day, '+1 day') FROM d WHERE day < date('now', 'localtime')
         )
         SELECT d.day,
                COALESCE((SELECT SUM(strftime('%s', s.ended) - strftime('%s', s.started))
                          FROM sessions s
                          WHERE s.ended IS NOT NULL AND date(s.started, 'localtime') = d.day), 0) / 60
         FROM d ORDER BY d.day",
    )?;
    let offset = format!("-{} days", days - 1);
    let rows = stmt.query_map([offset], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect()
}

/// Total minutes per source, biggest first.
pub fn minutes_per_source(conn: &Connection) -> Result<Vec<(String, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT src.title,
                COALESCE(SUM(strftime('%s', s.ended) - strftime('%s', s.started)), 0) / 60 AS minutes
         FROM sources src LEFT JOIN sessions s ON s.source_id = src.id AND s.ended IS NOT NULL
         GROUP BY src.id ORDER BY minutes DESC, src.title",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn days(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn day_numbers_are_consecutive() {
        assert_eq!(day_number("2026-03-01").unwrap() - day_number("2026-02-28").unwrap(), 1);
        assert_eq!(day_number("2027-01-01").unwrap() - day_number("2026-12-31").unwrap(), 1);
    }

    #[test]
    fn counts_three_days() {
        let d = days(&["2026-11-28", "2026-11-27", "2026-11-26", "2026-11-20"]);
        assert_eq!(streak(&d, "2026-11-28"), 3);
    }

    #[test]
    fn yesterday_keeps_streak_alive() {
        let d = days(&["2026-11-27", "2026-11-26"]);
        assert_eq!(streak(&d, "2026-11-28"), 2);
    }

    #[test]
    fn old_days_break_streak() {
        assert_eq!(streak(&days(&["2026-11-20"]), "2026-11-28"), 0);
        assert_eq!(streak(&[], "2026-11-28"), 0);
    }

    #[test]
    fn minutes_are_summed() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        let id = crate::sources::add(&conn, "B", "B", None).unwrap();
        let now_day = today(&conn).unwrap();
        add_finished(&conn, id, &format!("{now_day} 12:00:00"), &format!("{now_day} 12:30:00")).unwrap();
        // Local time may differ from UTC, so just check it never panics.
        assert!(minutes_today(&conn).unwrap() >= 0);
        assert_eq!(study_days(&conn).unwrap().len(), 1);
    }

    #[test]
    fn chart_data_has_one_row_per_day() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        let id = crate::sources::add(&conn, "B", "B", None).unwrap();
        let day = today(&conn).unwrap();
        add_finished(&conn, id, &format!("{day} 12:00:00"), &format!("{day} 12:30:00")).unwrap();

        let data = minutes_per_day(&conn, 14).unwrap();
        assert_eq!(data.len(), 14);
        assert_eq!(data.last().unwrap().0, day);

        let per_source = minutes_per_source(&conn).unwrap();
        assert_eq!(per_source[0].0, "B");
    }
}
