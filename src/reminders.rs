//! reminders.rs - decides WHEN to remind you to study.
//!
//! The window checks every minute. These functions only answer
//! yes/no, so they are easy to test. Sending the notification itself
//! happens in ui/window.rs.

/// Everything needed to decide about the daily reminder.
pub struct Reminder<'a> {
    pub enabled: bool,
    /// The time you chose, "HH:MM".
    pub time: &'a str,
    /// The current time, "HH:MM".
    pub now: &'a str,
    pub minutes_today: i64,
    pub goal: i64,
    /// The date (YYYY-MM-DD) of the last reminder we sent, or "".
    pub last_sent: &'a str,
    pub today: &'a str,
}

/// Remind once per day, after the chosen time, if the goal is not reached yet.
/// ("HH:MM" texts compare correctly because they are zero-padded.)
pub fn should_remind(r: &Reminder) -> bool {
    r.enabled && r.now >= r.time && r.minutes_today < r.goal && r.last_sent != r.today
}

/// Tell you once per day when you reach your goal.
pub fn goal_reached(enabled: bool, minutes_today: i64, goal: i64, last_sent: &str, today: &str) -> bool {
    enabled && goal > 0 && minutes_today >= goal && last_sent != today
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base<'a>() -> Reminder<'a> {
        Reminder { enabled: true, time: "20:00", now: "20:30", minutes_today: 10, goal: 30, last_sent: "", today: "2026-11-28" }
    }

    #[test]
    fn reminds_after_the_time() {
        assert!(should_remind(&base()));
    }

    #[test]
    fn waits_for_the_time() {
        assert!(!should_remind(&Reminder { now: "19:59", ..base() }));
    }

    #[test]
    fn stays_quiet_when_goal_is_done() {
        assert!(!should_remind(&Reminder { minutes_today: 30, ..base() }));
    }

    #[test]
    fn only_once_per_day() {
        assert!(!should_remind(&Reminder { last_sent: "2026-11-28", ..base() }));
        assert!(should_remind(&Reminder { last_sent: "2026-11-27", ..base() }));
    }

    #[test]
    fn off_means_off() {
        assert!(!should_remind(&Reminder { enabled: false, ..base() }));
    }

    #[test]
    fn goal_message_once() {
        assert!(goal_reached(true, 30, 30, "", "d"));
        assert!(!goal_reached(true, 29, 30, "", "d"));
        assert!(!goal_reached(true, 40, 30, "d", "d"));
        assert!(!goal_reached(false, 40, 30, "", "d"));
    }
}
