//! state.rs - shares a summary with the VS Code extension.
//!
//! Every time something changes, Molina writes `state.json` into the data
//! folder. The extension reads it to show your streak, today's minutes and
//! upcoming events. (The extension talks back through the `inbox` folder.)

use crate::{assignments, calendar, dates, db, inbox, sessions, settings};
use rusqlite::Connection;
use serde_json::{json, Value};

/// Builds the summary.
pub fn build(conn: &Connection) -> Value {
    let today = sessions::today(conn).unwrap_or_default();
    let all = assignments::list(conn).unwrap_or_default();
    let passed = all.iter().filter(|a| a.last_passed == Some(true)).count();
    let failed = all.iter().filter(|a| a.last_passed == Some(false)).count();
    let (typed, flagged) = inbox::totals(conn).unwrap_or((0, 0));

    let upcoming: Vec<Value> = calendar::upcoming(conn, &today, 30)
        .unwrap_or_default()
        .iter()
        .map(|e| json!({ "title": e.title, "day": e.day, "start": e.start, "end": e.end, "kind": e.kind }))
        .collect();
    let weak: Vec<Value> = assignments::weak_topics(conn)
        .unwrap_or_default()
        .iter()
        .map(|(topic, fails, passes)| json!({ "topic": topic, "failed": fails, "passed": passes }))
        .collect();

    json!({
        "version": 1,
        "today": today,
        "streak": sessions::current_streak(conn).unwrap_or(0),
        "minutesToday": sessions::minutes_today(conn).unwrap_or(0),
        "goalMinutes": settings::goal_minutes(conn),
        "projects": { "passed": passed, "failed": failed },
        "linesTyped": typed,
        "linesFlagged": flagged,
        "weakTopics": weak,
        "upcoming": upcoming,
        "weekStart": dates::week_start(&today),
    })
}

/// Writes `state.json` (a temporary file first, so readers never see half a file).
pub fn write(conn: &Connection) {
    let dir = db::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("state.json");
    let tmp = dir.join("state.json.tmp");
    if let Ok(text) = serde_json::to_string_pretty(&build(conn)) {
        if std::fs::write(&tmp, text).is_ok() {
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
            }
            let _ = std::fs::rename(&tmp, &file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_has_the_fields_the_extension_reads() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        calendar::add_event(&conn, "Exam", &dates::add_days(&sessions::today(&conn).unwrap(), 2).unwrap(), "10:00", "", "task", "").unwrap();
        let v = build(&conn);
        for key in ["streak", "minutesToday", "goalMinutes", "projects", "weakTopics", "upcoming"] {
            assert!(v.get(key).is_some(), "{key}");
        }
        assert_eq!(v["upcoming"][0]["title"], "Exam");
        assert_eq!(v["goalMinutes"], 30);
    }
}
