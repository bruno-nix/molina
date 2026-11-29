//! assignments.rs - practice projects Molina gives you.
//!
//! Each assignment is a small project. You build it in your practice repo
//! (`molina-practice`), push it, and Molina reviews it (see reviewer.rs).
//! Projects come from the language of the source you are studying.

use rusqlite::{params, Connection, Result};

/// The default name of the practice repo. Each user can choose their own
/// name in the setup or in Settings (see settings::practice_repo).
pub const DEFAULT_REPO: &str = "molina-practice";

/// A project idea before it is saved.
struct Template {
    topic: &'static str,
    title: &'static str,
    brief: &'static str,
    /// Words that must appear in your code, separated by commas.
    required: &'static str,
    /// Command Molina runs inside your folder.
    run: &'static str,
    /// Text your program must print.
    expect: &'static str,
    /// The file name you create.
    file: &'static str,
}

const RUST: &[Template] = &[
    Template { topic: "Functions", title: "Add two numbers",
        brief: "Write `fn add(a: i32, b: i32) -> i32` and print add(2, 3).",
        required: "fn add", run: "rustc main.rs -o app && ./app", expect: "5", file: "main.rs" },
    Template { topic: "Loops", title: "Count to five",
        brief: "Use a `for` loop to print 1 to 5, one number per line, then print Done.",
        required: "for", run: "rustc main.rs -o app && ./app", expect: "Done", file: "main.rs" },
    Template { topic: "Borrowing", title: "String length",
        brief: "Write a function that takes `&str` and returns its length. Print `length: 5` for \"hello\".",
        required: "&str", run: "rustc main.rs -o app && ./app", expect: "length: 5", file: "main.rs" },
    Template { topic: "Structs", title: "Book struct",
        brief: "Make a `struct Book` with title and pages. Print `Rust Book: 300`.",
        required: "struct", run: "rustc main.rs -o app && ./app", expect: "Rust Book: 300", file: "main.rs" },
];

const PYTHON: &[Template] = &[
    Template { topic: "Functions", title: "Add two numbers",
        brief: "Write `def add(a, b)` and print add(2, 3).",
        required: "def add", run: "python3 main.py", expect: "5", file: "main.py" },
    Template { topic: "Loops", title: "Count to five",
        brief: "Use a `for` loop to print 1 to 5, one per line, then print Done.",
        required: "for", run: "python3 main.py", expect: "Done", file: "main.py" },
    Template { topic: "Classes", title: "Book class",
        brief: "Make a `class Book` with title and pages. Print `Python Book: 300`.",
        required: "class", run: "python3 main.py", expect: "Python Book: 300", file: "main.py" },
    Template { topic: "Dictionaries", title: "Word counter",
        brief: "Count the words in \"a b a\" with a dict. Print `a: 2`.",
        required: "{", run: "python3 main.py", expect: "a: 2", file: "main.py" },
];

const JAVASCRIPT: &[Template] = &[
    Template { topic: "Functions", title: "Add two numbers",
        brief: "Write `function add(a, b)` and print add(2, 3).",
        required: "function add", run: "node main.js", expect: "5", file: "main.js" },
    Template { topic: "Loops", title: "Count to five",
        brief: "Use a `for` loop to print 1 to 5, one per line, then print Done.",
        required: "for", run: "node main.js", expect: "Done", file: "main.js" },
    Template { topic: "Arrays", title: "Sum an array",
        brief: "Sum [1, 2, 3, 4, 5] with `reduce`. Print `sum: 15`.",
        required: "reduce", run: "node main.js", expect: "sum: 15", file: "main.js" },
];

const C: &[Template] = &[
    Template { topic: "Functions", title: "Add two numbers",
        brief: "Write `int add(int a, int b)` and print add(2, 3) with printf.",
        required: "int add", run: "gcc -Wall -o app main.c && ./app", expect: "5", file: "main.c" },
    Template { topic: "Loops", title: "Count to five",
        brief: "Use a `for` loop to print 1 to 5, one per line, then print Done.",
        required: "for", run: "gcc -Wall -o app main.c && ./app", expect: "Done", file: "main.c" },
    Template { topic: "Pointers", title: "Swap two numbers",
        brief: "Write `void swap(int *a, int *b)`. Print `2 1` after swapping 1 and 2.",
        required: "int *", run: "gcc -Wall -o app main.c && ./app", expect: "2 1", file: "main.c" },
];

/// Picks the template list for a language (Python if unknown).
fn templates_for(language: &str) -> &'static [Template] {
    match language.trim().to_lowercase().as_str() {
        "rust" => RUST,
        "javascript" | "js" | "node" => JAVASCRIPT,
        "c" => C,
        _ => PYTHON,
    }
}

/// A saved assignment.
#[derive(Debug, Clone)]
pub struct Assignment {
    pub id: i64,
    pub topic: String,
    pub title: String,
    pub folder: String,
    pub brief: String,
    pub required: String,
    pub run_cmd: String,
    pub expect: String,
    /// Result of the latest review: `None` = never reviewed.
    pub last_passed: Option<bool>,
}

/// Turns "Add two numbers" into "add-two-numbers" for folder names.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// Creates the next assignment for a source and returns its id.
pub fn generate(conn: &Connection, source_id: i64) -> Result<i64> {
    let language: Option<String> = conn.query_row(
        "SELECT language FROM sources WHERE id = ?1",
        params![source_id],
        |r| r.get(0),
    )?;
    let list = templates_for(language.as_deref().unwrap_or("Python"));

    // Rotate through the templates so you do not get the same one twice in a row.
    let done: i64 = conn.query_row(
        "SELECT COUNT(*) FROM assignments WHERE source_id = ?1",
        params![source_id],
        |r| r.get(0),
    )?;
    let t = &list[done as usize % list.len()];

    conn.execute(
        "INSERT INTO assignments (source_id, topic, title, folder, brief, required, run_cmd, expect)
         VALUES (?1, ?2, ?3, '', ?4, ?5, ?6, ?7)",
        params![source_id, t.topic, t.title, "", t.required, t.run, t.expect],
    )?;
    let id = conn.last_insert_rowid();

    // The folder name needs the id, so we set it after inserting.
    let folder = format!("{:03}-{}", id, slug(t.title));
    let repo = crate::settings::practice_repo(conn);
    let brief = format!(
        "{}\n\nIn your practice repo `{}`, create the folder `{}` with the file `{}`. Then commit and push.",
        t.brief, repo, folder, t.file
    );
    conn.execute(
        "UPDATE assignments SET folder = ?1, brief = ?2 WHERE id = ?3",
        params![folder, brief, id],
    )?;
    Ok(id)
}

/// Lists assignments, newest first, with the result of the latest review.
pub fn list(conn: &Connection) -> Result<Vec<Assignment>> {
    let mut stmt = conn.prepare(
        "SELECT a.id, a.topic, a.title, a.folder, a.brief, a.required, a.run_cmd, a.expect,
                (SELECT passed FROM reviews r WHERE r.assignment_id = a.id ORDER BY r.id DESC LIMIT 1)
         FROM assignments a ORDER BY a.id DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        let passed: Option<i64> = row.get(8)?;
        Ok(Assignment {
            id: row.get(0)?,
            topic: row.get(1)?,
            title: row.get(2)?,
            folder: row.get(3)?,
            brief: row.get(4)?,
            required: row.get(5)?,
            run_cmd: row.get(6)?,
            expect: row.get(7)?,
            last_passed: passed.map(|p| p == 1),
        })
    })?;
    rows.collect()
}

/// Saves the result of a review.
pub fn record_review(conn: &Connection, assignment_id: i64, passed: bool, notes: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO reviews (assignment_id, passed, notes) VALUES (?1, ?2, ?3)",
        params![assignment_id, passed as i64, notes],
    )?;
    Ok(())
}

/// The notes from the latest review of an assignment, if any.
pub fn last_notes(conn: &Connection, assignment_id: i64) -> Option<String> {
    conn.query_row(
        "SELECT notes FROM reviews WHERE assignment_id = ?1 ORDER BY id DESC LIMIT 1",
        params![assignment_id],
        |r| r.get(0),
    )
    .ok()
}

/// Topics where you failed reviews: (topic, failures, passes), worst first.
pub fn weak_topics(conn: &Connection) -> Result<Vec<(String, i64, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT a.topic,
                SUM(CASE WHEN r.passed = 0 THEN 1 ELSE 0 END) AS fails,
                SUM(CASE WHEN r.passed = 1 THEN 1 ELSE 0 END) AS passes
         FROM reviews r JOIN assignments a ON a.id = r.assignment_id
         GROUP BY a.topic HAVING fails > 0 ORDER BY fails DESC, passes ASC",
    )?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (Connection, i64) {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::create_tables(&conn).unwrap();
        let id = crate::sources::add(&conn, "Rust Book", "Rust Book", Some("Rust")).unwrap();
        (conn, id)
    }

    #[test]
    fn slug_is_clean() {
        assert_eq!(slug("Add two numbers!"), "add-two-numbers");
    }

    #[test]
    fn generates_rust_assignment_with_folder() {
        let (conn, sid) = setup();
        let id = generate(&conn, sid).unwrap();
        let all = list(&conn).unwrap();
        assert_eq!(all[0].id, id);
        assert!(all[0].folder.ends_with("add-two-numbers"));
        assert!(all[0].brief.contains(DEFAULT_REPO));
        assert_eq!(all[0].last_passed, None);
    }

    #[test]
    fn rotates_templates() {
        let (conn, sid) = setup();
        generate(&conn, sid).unwrap();
        generate(&conn, sid).unwrap();
        let all = list(&conn).unwrap();
        assert_ne!(all[0].title, all[1].title);
    }

    #[test]
    fn failures_show_as_weak_topics() {
        let (conn, sid) = setup();
        let a = generate(&conn, sid).unwrap();
        record_review(&conn, a, false, "nope").unwrap();
        record_review(&conn, a, false, "again").unwrap();
        let weak = weak_topics(&conn).unwrap();
        assert_eq!(weak[0], ("Functions".to_string(), 2, 0));
        assert_eq!(list(&conn).unwrap()[0].last_passed, Some(false));
    }
}
