//! cards.rs - flashcards with spaced repetition (the SM-2 method).
//!
//! You rate each card: Again, Hard, Good or Easy. Easy cards come back later
//! and later; forgotten cards come back soon. This is the same idea used by
//! Anki and StudyFetch, and it needs no internet.
//!
//! Cloze cards hide a word: "Rust uses {{c1::ownership}} for memory safety"
//! shows "Rust uses [...] for memory safety" and the answer is "ownership".

use crate::dates;
use rusqlite::{params, Connection, Result};

/// How well you remembered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grade {
    Again,
    Hard,
    Good,
    Easy,
}

/// A flashcard.
#[derive(Debug, Clone)]
pub struct Card {
    pub id: i64,
    pub source_id: i64,
    pub front: String,
    pub back: String,
    pub kind: String,
    pub ease: f64,
    pub interval: i64,
    pub reps: i64,
    pub lapses: i64,
    pub due: String,
}

/// The new schedule after a review: (ease, interval in days, reps, lapses added).
pub fn next(ease: f64, interval: i64, reps: i64, grade: Grade) -> (f64, i64, i64, i64) {
    match grade {
        Grade::Again => ((ease - 0.2).max(1.3), 1, 0, 1),
        Grade::Hard => ((ease - 0.15).max(1.3), ((interval as f64 * 1.2).round() as i64).max(1), reps + 1, 0),
        Grade::Good => {
            let days = match reps {
                0 => 1,
                1 => 3,
                _ => ((interval as f64) * ease).round() as i64,
            };
            (ease, days.max(1), reps + 1, 0)
        }
        Grade::Easy => {
            let days = match reps {
                0 => 3,
                _ => ((interval as f64) * ease * 1.3).round() as i64,
            };
            (ease + 0.15, days.max(2), reps + 1, 0)
        }
    }
}

/// Splits a cloze text into (front with a hole, the hidden answer).
pub fn cloze(text: &str) -> Option<(String, String)> {
    let start = text.find("{{c1::")?;
    let after = &text[start + 6..];
    let end = after.find("}}")?;
    let answer = after[..end].to_string();
    let front = format!("{}[...]{}", &text[..start], &after[end + 2..]);
    Some((front, answer))
}

/// Adds a card. For kind "cloze", `front` holds the full text with {{c1::...}}.
pub fn add(conn: &Connection, source_id: i64, front: &str, back: &str, kind: &str) -> Result<i64> {
    let (front, back) = if kind == "cloze" {
        match cloze(front) {
            Some((f, b)) => (f, b),
            None => (front.to_string(), back.to_string()),
        }
    } else {
        (front.to_string(), back.to_string())
    };
    conn.execute(
        "INSERT INTO cards (source_id, front, back, kind) VALUES (?1, ?2, ?3, ?4)",
        params![source_id, front, back, kind],
    )?;
    Ok(conn.last_insert_rowid())
}

fn row(r: &rusqlite::Row) -> Result<Card> {
    Ok(Card {
        id: r.get(0)?,
        source_id: r.get(1)?,
        front: r.get(2)?,
        back: r.get(3)?,
        kind: r.get(4)?,
        ease: r.get(5)?,
        interval: r.get(6)?,
        reps: r.get(7)?,
        lapses: r.get(8)?,
        due: r.get(9)?,
    })
}

const COLUMNS: &str = "id, source_id, front, back, kind, ease, interval, reps, lapses, due";

/// Cards that are due today or earlier (oldest first).
pub fn due(conn: &Connection, source_id: i64, today: &str, limit: i64) -> Result<Vec<Card>> {
    let mut stmt = conn.prepare(&format!("SELECT {COLUMNS} FROM cards WHERE source_id = ?1 AND due <= ?2 ORDER BY due, id LIMIT ?3"))?;
    let rows = stmt.query_map(params![source_id, today, limit], row)?;
    rows.collect()
}

/// Every card of a source.
pub fn all(conn: &Connection, source_id: i64) -> Result<Vec<Card>> {
    let mut stmt = conn.prepare(&format!("SELECT {COLUMNS} FROM cards WHERE source_id = ?1 ORDER BY id"))?;
    let rows = stmt.query_map(params![source_id], row)?;
    rows.collect()
}

/// (total cards, cards due today) for a source.
pub fn counts(conn: &Connection, source_id: i64, today: &str) -> Result<(i64, i64)> {
    conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(CASE WHEN due <= ?2 THEN 1 ELSE 0 END), 0) FROM cards WHERE source_id = ?1",
        params![source_id, today],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
}

/// Saves a review and schedules the card.
pub fn review(conn: &Connection, card: &Card, grade: Grade, today: &str) -> Result<()> {
    let (ease, interval, reps, lapses) = next(card.ease, card.interval, card.reps, grade);
    let due = dates::add_days(today, interval).unwrap_or_else(|| today.to_string());
    conn.execute(
        "UPDATE cards SET ease = ?1, interval = ?2, reps = ?3, lapses = lapses + ?4, due = ?5 WHERE id = ?6",
        params![ease, interval, reps, lapses, due, card.id],
    )?;
    Ok(())
}

/// Deletes a card.
pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM cards WHERE id = ?1", params![id])?;
    Ok(())
}

/// Reads cards from text: one card per line, front and back separated by a TAB
/// (the format Anki and Quizlet export), a semicolon, or " | ".
pub fn parse_import(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let (a, b) = line.split_once('\t').or_else(|| line.split_once(" | ")).or_else(|| line.split_once(';'))?;
            let (a, b) = (a.trim(), b.trim());
            (!a.is_empty() && !b.is_empty()).then(|| (a.to_string(), b.to_string()))
        })
        .collect()
}

/// Cards as TAB-separated lines (open in Anki or Quizlet import).
pub fn export_tsv(cards: &[Card]) -> String {
    cards.iter().map(|c| format!("{}\t{}", c.front.replace('\t', " ").replace('\n', " "), c.back.replace('\t', " ").replace('\n', " "))).collect::<Vec<_>>().join("\n")
}

/// Builds a multiple-choice question: the right answer plus up to 3 wrong ones
/// taken from other cards. Returns (options, index of the right one).
pub fn quiz_options(card: &Card, others: &[Card], seed: u64) -> (Vec<String>, usize) {
    let mut options: Vec<String> = others.iter().filter(|o| o.id != card.id && o.back != card.back).map(|o| o.back.clone()).collect();
    options.dedup();
    // A simple shuffle from the seed (no random library needed).
    let mut state = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let mut pick = |n: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as usize % n.max(1)
    };
    let mut chosen: Vec<String> = Vec::new();
    while chosen.len() < 3 && !options.is_empty() {
        let i = pick(options.len());
        chosen.push(options.remove(i));
    }
    let at = pick(chosen.len() + 1);
    chosen.insert(at, card.back.clone());
    (chosen, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (Connection, i64) {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        let sid = crate::sources::add(&conn, "Rust Book", "x", None).unwrap();
        (conn, sid)
    }

    #[test]
    fn good_answers_space_out_over_time() {
        let (e1, d1, r1, _) = next(2.5, 0, 0, Grade::Good);
        assert_eq!((d1, r1), (1, 1));
        let (e2, d2, r2, _) = next(e1, d1, r1, Grade::Good);
        assert_eq!((d2, r2), (3, 2));
        let (_, d3, _, _) = next(e2, d2, r2, Grade::Good);
        assert_eq!(d3, 8); // 3 days * 2.5, rounded
    }

    #[test]
    fn again_resets_and_lowers_ease() {
        let (ease, interval, reps, lapses) = next(2.5, 10, 5, Grade::Again);
        assert_eq!((interval, reps, lapses), (1, 0, 1));
        assert!((ease - 2.3).abs() < 1e-9);
        assert!(next(1.3, 1, 0, Grade::Again).0 >= 1.3);
    }

    #[test]
    fn easy_is_longer_than_good() {
        assert!(next(2.5, 6, 2, Grade::Easy).1 > next(2.5, 6, 2, Grade::Good).1);
    }

    #[test]
    fn cloze_hides_the_answer() {
        let (front, back) = cloze("Rust uses {{c1::ownership}} for safety").unwrap();
        assert_eq!(front, "Rust uses [...] for safety");
        assert_eq!(back, "ownership");
        assert!(cloze("no hole here").is_none());
    }

    #[test]
    fn reviewing_moves_the_due_date() {
        let (conn, sid) = setup();
        add(&conn, sid, "What is a Vec?", "A growable array", "basic").unwrap();
        let today = crate::sessions::today(&conn).unwrap();
        let card = due(&conn, sid, &today, 10).unwrap().remove(0);
        review(&conn, &card, Grade::Good, &today).unwrap();
        assert_eq!(counts(&conn, sid, &today).unwrap(), (1, 0));
        assert_eq!(all(&conn, sid).unwrap()[0].due, dates::add_days(&today, 1).unwrap());
    }

    #[test]
    fn imports_anki_and_quizlet_text() {
        let text = "front one\tback one\n# comment\nfront two | back two\n\nbad line\nq;a";
        let cards = parse_import(text);
        assert_eq!(cards.len(), 3);
        assert_eq!(cards[1], ("front two".to_string(), "back two".to_string()));
    }

    #[test]
    fn quiz_contains_the_right_answer_once() {
        let (conn, sid) = setup();
        for i in 0..5 {
            add(&conn, sid, &format!("q{i}"), &format!("a{i}"), "basic").unwrap();
        }
        let cards = all(&conn, sid).unwrap();
        let (options, right) = quiz_options(&cards[2], &cards, 42);
        assert_eq!(options.len(), 4);
        assert_eq!(options[right], "a2");
        assert_eq!(options.iter().filter(|o| *o == "a2").count(), 1);
    }

    #[test]
    fn export_round_trips() {
        let (conn, sid) = setup();
        add(&conn, sid, "front", "back", "basic").unwrap();
        let text = export_tsv(&all(&conn, sid).unwrap());
        assert_eq!(parse_import(&text), vec![("front".to_string(), "back".to_string())]);
    }
}
