//! secrets.rs - where API keys are kept safely.
//!
//! RULES (security):
//!   - A key is stored in the system keyring (GNOME Keyring, KWallet ...) through
//!     `secret-tool` when it exists. The key is sent on stdin, never on the
//!     command line, so other programs cannot see it in the process list.
//!   - If there is no keyring, the key goes in a private file (folder mode 700,
//!     file mode 600) inside ~/.config/molina/secrets, NOT in the data folder,
//!     so exports, reports and backups of your data never contain it.
//!   - Keys are never written to the database, logs, reports or state.json.

use crate::reviewer::host_command;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// Where a key ended up.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Where {
    Keyring,
    File,
}

/// Only simple names are allowed (stops path tricks like "../x").
fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn file_for(base: &Path, name: &str) -> PathBuf {
    base.join("secrets").join(name)
}

/// Makes a folder only you can open.
fn private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

/// Saves a key. `use_keyring = false` skips the system keyring (used by tests).
pub fn store(base: &Path, name: &str, secret: &str, use_keyring: bool) -> Result<Where, String> {
    if !valid_name(name) {
        return Err("Invalid key name.".to_string());
    }
    if use_keyring {
        let child = host_command("secret-tool")
            .args(["store", &format!("--label=Molina {name}"), "service", "molina", "account", name])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut child) = child {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(secret.as_bytes());
            }
            if child.wait().map(|s| s.success()).unwrap_or(false) {
                let _ = std::fs::remove_file(file_for(base, name)); // no leftover plain copy
                return Ok(Where::Keyring);
            }
        }
    }
    use std::os::unix::fs::PermissionsExt;
    let dir = base.join("secrets");
    private_dir(&dir).map_err(|e| e.to_string())?;
    let file = file_for(base, name);
    std::fs::write(&file, secret).map_err(|e| e.to_string())?;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
    Ok(Where::File)
}

/// Reads a key (keyring first, then the private file).
pub fn load(base: &Path, name: &str, use_keyring: bool) -> Option<String> {
    if !valid_name(name) {
        return None;
    }
    if use_keyring {
        if let Ok(out) = host_command("secret-tool").args(["lookup", "service", "molina", "account", name]).stderr(Stdio::null()).output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !text.is_empty() {
                    return Some(text);
                }
            }
        }
    }
    std::fs::read_to_string(file_for(base, name)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Removes a key everywhere.
pub fn delete(base: &Path, name: &str, use_keyring: bool) {
    if !valid_name(name) {
        return;
    }
    if use_keyring {
        let _ = host_command("secret-tool").args(["clear", "service", "molina", "account", name]).stderr(Stdio::null()).status();
    }
    let _ = std::fs::remove_file(file_for(base, name));
}

/// The folder for fallback key files: ~/.config/molina (not the data folder).
pub fn base_dir() -> PathBuf {
    crate::config::config_dir()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("molina-secrets-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn stores_and_loads_from_a_private_file() {
        let base = temp("a");
        assert_eq!(store(&base, "groq", "gsk_test_123", false).unwrap(), Where::File);
        assert_eq!(load(&base, "groq", false).as_deref(), Some("gsk_test_123"));
        let mode = std::fs::metadata(base.join("secrets/groq")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let dir_mode = std::fs::metadata(base.join("secrets")).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700);
        delete(&base, "groq", false);
        assert_eq!(load(&base, "groq", false), None);
    }

    #[test]
    fn rejects_names_that_could_escape_the_folder() {
        let base = temp("b");
        assert!(store(&base, "../evil", "x", false).is_err());
        assert!(store(&base, "", "x", false).is_err());
        assert_eq!(load(&base, "a/b", false), None);
    }
}
