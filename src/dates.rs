//! dates.rs - simple calendar maths on "YYYY-MM-DD" texts.
//!
//! We turn a date into a "day number" (days since 1970-01-01) so we can add,
//! subtract and compare days. No time zone library is needed for this.

/// "2026-11-29" -> day number.  (The well-known "days from civil" formula.)
pub fn day_number(date: &str) -> Option<i64> {
    let mut parts = date.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12; // March = 0 ... February = 11
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

/// Day number -> "2026-11-29".
pub fn from_number(n: i64) -> String {
    let z = n + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

/// Adds (or subtracts) days to a date text.
pub fn add_days(date: &str, days: i64) -> Option<String> {
    day_number(date).map(|n| from_number(n + days))
}

/// Day of the week: 0 = Sunday ... 6 = Saturday.
pub fn weekday(date: &str) -> Option<i64> {
    // 1970-01-01 was a Thursday (4).
    day_number(date).map(|n| (n + 4).rem_euclid(7))
}

/// Short weekday names, Sunday first.
pub const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// Short month names.
pub const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// Month number (1-12) of a date text.
pub fn month_of(date: &str) -> Option<usize> {
    date.get(5..7)?.parse().ok()
}

/// Day of month of a date text.
pub fn day_of(date: &str) -> Option<usize> {
    date.get(8..10)?.parse().ok()
}

/// The Sunday that starts the week containing `date`.
pub fn week_start(date: &str) -> Option<String> {
    add_days(date, -weekday(date)?)
}

/// Moves a date by whole months (the day is kept, but never above 28 so it always exists).
pub fn add_months(date: &str, months: i64) -> Option<String> {
    let y: i64 = date.get(0..4)?.parse().ok()?;
    let m: i64 = date.get(5..7)?.parse().ok()?;
    let d: i64 = date.get(8..10)?.parse().ok()?;
    let index = y * 12 + (m - 1) + months;
    Some(format!("{:04}-{:02}-{:02}", index.div_euclid(12), index.rem_euclid(12) + 1, d.min(28)))
}

/// The first day of the month a date is in.
pub fn month_start(date: &str) -> Option<String> {
    Some(format!("{}-01", date.get(0..7)?))
}

/// "2026-11-30" -> "Mon 30 Nov".
pub fn pretty_day(date: &str) -> String {
    match (weekday(date), day_of(date), month_of(date)) {
        (Some(w), Some(d), Some(m)) if (1..=12).contains(&m) => format!("{} {d} {}", &WEEKDAYS[w as usize][..3], MONTHS[m - 1]),
        _ => date.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        for d in ["1970-01-01", "2026-11-29", "2028-02-29", "2000-03-01", "2026-12-31"] {
            assert_eq!(from_number(day_number(d).unwrap()), d);
        }
    }

    #[test]
    fn adds_days_across_months_and_years() {
        assert_eq!(add_days("2026-11-29", 5).unwrap(), "2026-12-04");
        assert_eq!(add_days("2026-12-31", 1).unwrap(), "2027-01-01");
        assert_eq!(add_days("2026-03-01", -1).unwrap(), "2026-02-28");
    }

    #[test]
    fn finds_the_weekday() {
        assert_eq!(weekday("1970-01-01"), Some(4)); // Thursday
        assert_eq!(weekday("2026-11-29"), Some(0)); // Sunday
        assert_eq!(week_start("2026-12-02").unwrap(), "2026-11-29");
    }

    #[test]
    fn moves_by_months() {
        assert_eq!(add_months("2026-11-30", 1).unwrap(), "2026-12-28");
        assert_eq!(add_months("2026-01-15", -1).unwrap(), "2025-12-15");
        assert_eq!(month_start("2026-11-30").unwrap(), "2026-11-01");
    }

    #[test]
    fn writes_friendly_days() {
        assert_eq!(pretty_day("2026-11-30"), "Mon 30 Nov");
        assert_eq!(pretty_day("oops"), "oops");
    }

    #[test]
    fn rejects_bad_dates() {
        assert_eq!(day_number("not a date"), None);
        assert_eq!(day_number("2026-13-01"), None);
    }
}
