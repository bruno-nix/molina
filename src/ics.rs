//! ics.rs - reads calendar files (.ics).
//!
//! Google Calendar, Outlook, Apple Calendar and Thunderbird can all share a
//! calendar as an ".ics" file or a link ("secret address in iCal format").
//! This file turns that text into a list of events.
//!
//! Supported: title, start, end, all-day events, simple repeats (daily and
//! weekly). Not supported: complicated repeat rules and time zone names
//! (times with a zone name are shown as written).

use crate::dates;

/// One event read from the file.
#[derive(Debug, Clone, PartialEq)]
pub struct IcsEvent {
    pub title: String,
    pub day: String,   // YYYY-MM-DD
    pub start: String, // HH:MM, empty for all-day
    pub end: String,
    /// True if the times are in UTC (they end with Z) and must be converted to local time.
    pub utc: bool,
    pub rule: Option<Rule>,
}

/// A simple repeat rule.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub weekly: bool,
    pub interval: i64,
    /// Weekdays for weekly rules, 0 = Sunday. Empty = same weekday as the start.
    pub days: Vec<i64>,
    pub until: Option<String>,
    pub count: Option<usize>,
}

/// Joins "folded" lines: a line starting with a space continues the previous one.
fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.replace("\r\n", "\n").split('\n') {
        if (raw.starts_with(' ') || raw.starts_with('\t')) && !lines.is_empty() {
            lines.last_mut().unwrap().push_str(&raw[1..]);
        } else {
            lines.push(raw.to_string());
        }
    }
    lines
}

/// Removes the escapes used in calendar text (`\,` `\;` `\n` `\\`).
fn unescape(text: &str) -> String {
    text.replace("\\n", " ").replace("\\N", " ").replace("\\,", ",").replace("\\;", ";").replace("\\\\", "\\")
}

/// "20261129T090000Z" -> ("2026-11-29", "09:00", true).  All-day: time is "".
fn parse_value(value: &str) -> Option<(String, String, bool)> {
    let v = value.trim();
    let utc = v.ends_with('Z');
    let v = v.trim_end_matches('Z');
    let (date, time) = match v.split_once('T') {
        Some((d, t)) => (d, t),
        None => (v, ""),
    };
    if date.len() != 8 || !date.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let day = format!("{}-{}-{}", &date[0..4], &date[4..6], &date[6..8]);
    let time = if time.len() >= 4 { format!("{}:{}", &time[0..2], &time[2..4]) } else { String::new() };
    Some((day, time, utc))
}

/// Reads a rule like "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE;UNTIL=20261231".
fn parse_rule(text: &str) -> Option<Rule> {
    let mut freq = String::new();
    let mut rule = Rule { weekly: false, interval: 1, days: Vec::new(), until: None, count: None };
    for part in text.split(';') {
        let (key, value) = part.split_once('=')?;
        match key {
            "FREQ" => freq = value.to_string(),
            "INTERVAL" => rule.interval = value.parse().unwrap_or(1).max(1),
            "COUNT" => rule.count = value.parse().ok(),
            "UNTIL" => rule.until = parse_value(value).map(|(d, _, _)| d),
            "BYDAY" => {
                rule.days = value
                    .split(',')
                    .filter_map(|d| {
                        // Keep only the last two letters ("2MO" -> "MO").
                        let code = &d[d.len().saturating_sub(2)..];
                        ["SU", "MO", "TU", "WE", "TH", "FR", "SA"].iter().position(|c| *c == code).map(|p| p as i64)
                    })
                    .collect()
            }
            _ => {}
        }
    }
    match freq.as_str() {
        "DAILY" => Some(rule),
        "WEEKLY" => {
            rule.weekly = true;
            Some(rule)
        }
        _ => None, // monthly/yearly repeats are not supported
    }
}

/// Reads all events from calendar text.
pub fn parse(text: &str) -> Vec<IcsEvent> {
    let mut events = Vec::new();
    let mut current: Option<IcsEvent> = None;
    let mut end_seen = false;

    for line in unfold(text) {
        let line = line.trim_end();
        if line == "BEGIN:VEVENT" {
            current = Some(IcsEvent { title: String::new(), day: String::new(), start: String::new(), end: String::new(), utc: false, rule: None });
            end_seen = false;
        } else if line == "END:VEVENT" {
            if let Some(mut ev) = current.take() {
                if !ev.day.is_empty() {
                    if ev.title.is_empty() {
                        ev.title = "(no title)".to_string();
                    }
                    if !end_seen {
                        ev.end = String::new();
                    }
                    events.push(ev);
                }
            }
        } else if let Some(ev) = current.as_mut() {
            // A line is "NAME;PARAMS:VALUE". Split at the first colon.
            let Some((name_part, value)) = line.split_once(':') else { continue };
            let name = name_part.split(';').next().unwrap_or("");
            match name {
                "SUMMARY" => ev.title = unescape(value),
                "DTSTART" => {
                    if let Some((day, time, utc)) = parse_value(value) {
                        ev.day = day;
                        ev.start = time;
                        ev.utc = utc;
                    }
                }
                "DTEND" => {
                    if let Some((_, time, _)) = parse_value(value) {
                        ev.end = time;
                        end_seen = true;
                    }
                }
                "RRULE" => ev.rule = parse_rule(value),
                _ => {}
            }
        }
    }
    events
}

/// All the days an event happens on, between its start and `horizon` (a date text).
/// An event without a repeat rule happens once.
pub fn occurrences(ev: &IcsEvent, horizon: &str) -> Vec<String> {
    let Some(rule) = &ev.rule else { return vec![ev.day.clone()] };
    let (Some(first), Some(limit)) = (dates::day_number(&ev.day), dates::day_number(horizon)) else {
        return vec![ev.day.clone()];
    };
    let until = rule.until.as_deref().and_then(dates::day_number).unwrap_or(i64::MAX).min(limit);
    let start_week = first - dates::weekday(&ev.day).unwrap_or(0);

    let mut days = Vec::new();
    let mut n = first;
    while n <= until && days.len() < 400 {
        let date = dates::from_number(n);
        let weekday = dates::weekday(&date).unwrap_or(0);
        let hit = if rule.weekly {
            let wanted = if rule.days.is_empty() { vec![dates::weekday(&ev.day).unwrap_or(0)] } else { rule.days.clone() };
            ((n - start_week) / 7) % rule.interval == 0 && wanted.contains(&weekday)
        } else {
            (n - first) % rule.interval == 0
        };
        if hit {
            days.push(date);
            if rule.count.is_some_and(|c| days.len() >= c) {
                break;
            }
        }
        n += 1;
    }
    if days.is_empty() {
        days.push(ev.day.clone());
    }
    days
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:Rust class\\, room 4\r\nDTSTART:20261130T090000Z\r\nDTEND:20261130T103000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Holiday\r\nDTSTART;VALUE=DATE:20261225\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Study group with a very long\r\n  title that is folded\r\nDTSTART;TZID=Europe/Paris:20261201T180000\r\nDTEND;TZID=Europe/Paris:20261201T190000\r\nRRULE:FREQ=WEEKLY;COUNT=3\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    #[test]
    fn reads_titles_dates_and_times() {
        let events = parse(SAMPLE);
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].title, "Rust class, room 4");
        assert_eq!((events[0].day.as_str(), events[0].start.as_str(), events[0].end.as_str()), ("2026-11-30", "09:00", "10:30"));
        assert!(events[0].utc);
    }

    #[test]
    fn all_day_events_have_no_time() {
        let e = &parse(SAMPLE)[1];
        assert_eq!((e.day.as_str(), e.start.as_str()), ("2026-12-25", ""));
    }

    #[test]
    fn unfolds_long_lines() {
        assert_eq!(parse(SAMPLE)[2].title, "Study group with a very long title that is folded");
    }

    #[test]
    fn weekly_repeat_with_count() {
        let e = &parse(SAMPLE)[2];
        assert_eq!(occurrences(e, "2027-12-31"), vec!["2026-12-01", "2026-12-08", "2026-12-15"]);
    }

    #[test]
    fn weekly_repeat_on_chosen_days_until_a_date() {
        let ev = IcsEvent {
            title: "x".into(), day: "2026-11-30".into(), start: "".into(), end: "".into(), utc: false,
            rule: parse_rule("FREQ=WEEKLY;BYDAY=MO,WE;UNTIL=20261207"),
        };
        assert_eq!(occurrences(&ev, "2027-01-01"), vec!["2026-11-30", "2026-12-02", "2026-12-07"]);
    }

    #[test]
    fn unsupported_repeats_happen_once() {
        assert_eq!(parse_rule("FREQ=MONTHLY"), None);
        let ev = IcsEvent { title: "x".into(), day: "2026-11-30".into(), start: "".into(), end: "".into(), utc: false, rule: None };
        assert_eq!(occurrences(&ev, "2027-01-01"), vec!["2026-11-30"]);
    }
}
