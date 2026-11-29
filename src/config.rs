//! config.rs - remembers WHERE Molina keeps its data.
//!
//! The database lives inside the data folder, so we cannot store the folder
//! choice in the database. Instead a tiny file remembers it:
//!   ~/.config/molina/config      (one line:  data_dir=/some/folder)
//! The VS Code extension reads the same file, so both always agree.

use std::path::PathBuf;

/// `~/.config/molina`
pub fn config_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    match std::env::var("XDG_CONFIG_HOME") {
        Ok(dir) if !dir.is_empty() => PathBuf::from(dir).join("molina"),
        _ => PathBuf::from(home).join(".config/molina"),
    }
}

/// The config file path.
pub fn config_file() -> PathBuf {
    config_dir().join("config")
}

/// Reads `data_dir=...` from a config text. Empty lines and # comments are ignored.
pub fn parse_data_dir(text: &str) -> Option<PathBuf> {
    text.lines()
        .map(|l| l.trim())
        .filter(|l| !l.starts_with('#'))
        .find_map(|l| l.strip_prefix("data_dir="))
        .map(|v| v.trim())
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The folder the user chose, if any.
pub fn chosen_data_dir() -> Option<PathBuf> {
    std::fs::read_to_string(config_file()).ok().and_then(|t| parse_data_dir(&t))
}

/// Has the user already chosen a data folder? (False = first run.)
pub fn is_set() -> bool {
    chosen_data_dir().is_some()
}

/// Saves the chosen data folder.
pub fn save_data_dir(dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(config_dir())?;
    std::fs::write(config_file(), format!("# Molina config. Delete this file to run first-time setup again.\ndata_dir={}\n", dir.display()))
}

/// Folders we suggest on first run: (label, explanation, path).
pub fn suggestions() -> Vec<(String, String, PathBuf)> {
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".to_string()));
    vec![
        (
            "Default".to_string(),
            "Hidden app folder. Good if you do not need to browse the files.".to_string(),
            home.join(".local/share/molina"),
        ),
        (
            "Documents".to_string(),
            "A visible Molina folder in Documents. Easy to back up and to find your reports.".to_string(),
            home.join("Documents/Molina"),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_data_dir_line() {
        let text = "# comment\n\ndata_dir=/home/me/Documents/Molina\n";
        assert_eq!(parse_data_dir(text), Some(PathBuf::from("/home/me/Documents/Molina")));
    }

    #[test]
    fn empty_or_missing_means_none() {
        assert_eq!(parse_data_dir(""), None);
        assert_eq!(parse_data_dir("data_dir=\n"), None);
        assert_eq!(parse_data_dir("# data_dir=/x"), None);
    }

    #[test]
    fn suggestions_include_default_and_documents() {
        let s = suggestions();
        assert!(s[0].2.ends_with(".local/share/molina"));
        assert!(s[1].2.ends_with("Documents/Molina"));
    }
}
