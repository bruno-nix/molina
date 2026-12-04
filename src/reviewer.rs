//! reviewer.rs - checks your practice project on GitHub.
//!
//! Steps:
//!   1. Download (git clone) your public repo `github.com/<you>/molina-practice`.
//!   2. Check the project's folder exists.
//!   3. Check the code contains the words the assignment asks for.
//!   4. Run the project and check it works and prints the expected text.
//!
//! Honest limit: this checks structure, that it runs, and its output.
//! It does not prove every possible input is handled.

use crate::assignments::Assignment;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where your practice projects are.
#[derive(Clone)]
pub enum Target {
    /// A public GitHub repo: Molina downloads it.
    GitHub { user: String, repo: String },
    /// A folder on your computer: Molina uses it directly.
    Local(PathBuf),
}

/// The result of a review.
pub struct Outcome {
    pub passed: bool,
    /// Plain-language notes: what is right and what to fix.
    pub notes: String,
}

/// Starts a command. Inside Flatpak the sandbox has no git or compilers,
/// so we ask the host system to run it with `flatpak-spawn --host`.
pub fn host_command(program: &str) -> Command {
    if std::env::var("FLATPAK_ID").is_ok() {
        let mut cmd = Command::new("flatpak-spawn");
        cmd.args(["--host", program]);
        cmd
    } else {
        Command::new(program)
    }
}

/// A project folder is one plain name (no path tricks).
pub fn safe_folder_name(name: &str) -> bool {
    !name.is_empty() && name != "." && !name.contains(['/', '\\', '\0']) && !name.contains("..")
}

/// Returns the required words that are missing from your code.
pub fn missing_words(code: &str, required: &str) -> Vec<String> {
    required
        .split(',')
        .map(|w| w.trim())
        .filter(|w| !w.is_empty() && !code.contains(w))
        .map(|w| w.to_string())
        .collect()
}

/// Is the expected text inside the program's output? (Empty = no check.)
pub fn output_matches(output: &str, expect: &str) -> bool {
    expect.is_empty() || output.contains(expect)
}

/// Joins all small text files in a folder into one big string.
fn read_code(folder: &Path) -> String {
    let mut code = String::new();
    if let Ok(entries) = std::fs::read_dir(folder) {
        for entry in entries.flatten() {
            let path = entry.path();
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            if path.is_file() && !hidden {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    if text.len() < 200_000 {
                        code.push_str(&text);
                        code.push('\n');
                    }
                }
            }
        }
    }
    code
}

/// Reviews one assignment. `flagged_lines` comes from the VS Code extension.
pub fn review(target: &Target, a: &Assignment, flagged_lines: i64) -> Outcome {
    // 1. Find the project folder: use your local folder, or download your repo.
    let tmp = std::env::temp_dir().join(format!("molina-review-{}", a.id));
    let mut downloaded = false;
    let root: PathBuf = match target {
        Target::Local(path) => path.clone(),
        Target::GitHub { user, repo } => {
            if user.trim().is_empty() {
                return Outcome {
                    passed: false,
                    notes: "Set your GitHub username in Settings first (or choose a local folder).".to_string(),
                };
            }
            let _ = std::fs::remove_dir_all(&tmp);
            // `timeout` stops it if GitHub is slow.
            let url = format!("https://github.com/{user}/{repo}.git");
            let clone = host_command("timeout")
                .args(["60", "git", "clone", "--depth", "1", &url])
                .arg(&tmp)
                .env("GIT_TERMINAL_PROMPT", "0")
                .output();
            match clone {
                Ok(out) if out.status.success() => {}
                _ => {
                    return Outcome {
                        passed: false,
                        notes: format!("Could not download github.com/{user}/{repo}. Create it as a PUBLIC repo and push your work."),
                    }
                }
            }
            downloaded = true;
            tmp.clone()
        }
    };

    // 2. Does the folder exist? (The folder name must be a plain name: no "..", no slashes.)
    if !safe_folder_name(&a.folder) {
        return Outcome { passed: false, notes: "This project has an invalid folder name.".to_string() };
    }
    let folder = root.join(&a.folder);
    if !folder.is_dir() {
        if downloaded {
            let _ = std::fs::remove_dir_all(&tmp);
        }
        return Outcome {
            passed: false,
            notes: format!("Folder `{}` was not found. Did you create it (and push, if you use GitHub)?", a.folder),
        };
    }

    let mut problems: Vec<String> = Vec::new();

    // 3. Required words.
    let code = read_code(&folder);
    let missing = missing_words(&code, &a.required);
    if !missing.is_empty() {
        problems.push(format!("Your code should use: {}.", missing.join(", ")));
    }

    // 4. Run it.
    let run = host_command("timeout")
        .args(["60", "sh", "-c", &a.run_cmd])
        .current_dir(&folder)
        .output();
    match run {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).to_string();
            if !out.status.success() {
                let tail: Vec<&str> = stderr.lines().rev().take(4).collect();
                let tail: Vec<&str> = tail.into_iter().rev().collect();
                problems.push(format!("It did not run. Error: {}", tail.join(" | ")));
            } else if !output_matches(&stdout, &a.expect) {
                problems.push(format!("It ran, but the output should contain `{}`.", a.expect));
            }
        }
        Err(_) => problems.push("Molina could not run your project.".to_string()),
    }

    if downloaded {
        let _ = std::fs::remove_dir_all(&tmp);
    }

    let mut notes = if problems.is_empty() {
        "Passed. Your project runs and follows the brief.".to_string()
    } else {
        problems.join(" ")
    };
    if flagged_lines > 0 {
        notes.push_str(&format!(
            " Code check: {flagged_lines} lines were pasted or inserted by a tool. Make sure you understand them."
        ));
    }
    Outcome { passed: problems.is_empty(), notes }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names_cannot_escape() {
        assert!(safe_folder_name("001-add-two-numbers"));
        for bad in ["", "..", "../x", "a/b", "/etc", "a\\b"] {
            assert!(!safe_folder_name(bad), "{bad}");
        }
    }

    #[test]
    fn finds_missing_words() {
        assert_eq!(missing_words("fn main() {}", "fn add, main"), vec!["fn add"]);
        assert!(missing_words("def add(): pass", "def add").is_empty());
    }

    #[test]
    fn checks_output() {
        assert!(output_matches("1\n2\nDone\n", "Done"));
        assert!(!output_matches("1\n2\n", "Done"));
        assert!(output_matches("anything", ""));
    }
}
