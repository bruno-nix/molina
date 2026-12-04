//! integrity.rs - makes reports tamper-evident.
//!
//! HOW IT WORKS (plain words):
//!   1. A report is turned into one exact piece of text ("canonical JSON":
//!      keys sorted, no spaces).
//!   2. We compute a SHA-256 fingerprint (hash) of that text.
//!   3. We also compute an HMAC signature, which needs a secret key kept in
//!      `<data folder>/keys/report.key`. Change one letter in the report and
//!      the hash and the signature no longer match, so the report is flagged.
//!
//! HONEST LIMITS: this detects edits made without the key. Someone who owns
//! the key (anyone with access to your computer) could re-sign a changed
//! report. It is evidence, not an unbreakable seal. Every report also stores
//! the hash of the previous one (a chain), so deleting or reordering reports
//! can be noticed. Publishing a report's hash (for example in a GitHub commit)
//! gives it a date nobody can change.

use hmac::{Hmac, KeyInit, Mac};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

type HmacSha256 = Hmac<Sha256>;

/// The result of checking a report.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Verdict {
    /// Fingerprint and signature both match.
    Genuine,
    /// Something was changed after the report was made.
    Modified,
    /// The report has no signature at all.
    Unsigned,
}

/// Loads the secret key, creating it the first time.
pub fn load_key(data_dir: &Path) -> Vec<u8> {
    let file = data_dir.join("keys").join("report.key");
    if let Ok(text) = std::fs::read_to_string(&file) {
        if let Ok(bytes) = hex::decode(text.trim()) {
            if bytes.len() == 32 {
                return bytes;
            }
        }
    }
    // Make 32 random bytes from the operating system.
    let mut bytes = [0u8; 32];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        use std::io::Read;
        let _ = f.read_exact(&mut bytes);
    }
    use std::os::unix::fs::PermissionsExt;
    let dir = file.parent().unwrap_or(Path::new("."));
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    let _ = std::fs::write(&file, hex::encode(bytes));
    let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600));
    bytes.to_vec()
}

/// The exact text that is fingerprinted. serde_json keeps object keys sorted.
pub fn canonical(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// SHA-256 of text, as hex.
pub fn sha256_hex(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

/// HMAC-SHA256 of text with the key, as hex.
pub fn hmac_hex(text: &str, key: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(key).expect("any key length works");
    mac.update(text.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

/// Compares two texts without stopping at the first difference.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Adds an "integrity" block to a report. `previous` is the hash of the last report ("" if none).
pub fn seal(report: Value, key: &[u8], created: &str, previous: &str) -> Value {
    let mut map: Map<String, Value> = match report {
        Value::Object(m) => m,
        other => {
            let mut m = Map::new();
            m.insert("data".to_string(), other);
            m
        }
    };
    map.remove("integrity");
    // The creation time and the previous hash are part of what is signed.
    map.insert("created".to_string(), json!(created));
    map.insert("previous".to_string(), json!(previous));
    let text = canonical(&Value::Object(map.clone()));
    map.insert(
        "integrity".to_string(),
        json!({ "algorithm": "SHA-256 + HMAC-SHA256", "hash": sha256_hex(&text), "signature": hmac_hex(&text, key) }),
    );
    Value::Object(map)
}

/// Checks a sealed report.
pub fn verify(sealed: &Value, key: &[u8]) -> Verdict {
    let Value::Object(map) = sealed else { return Verdict::Unsigned };
    let Some(block) = map.get("integrity").and_then(|b| b.as_object()) else { return Verdict::Unsigned };
    let (Some(hash), Some(signature)) = (block.get("hash").and_then(|h| h.as_str()), block.get("signature").and_then(|s| s.as_str())) else {
        return Verdict::Unsigned;
    };
    let mut body = map.clone();
    body.remove("integrity");
    let text = canonical(&Value::Object(body));
    if same(&sha256_hex(&text), hash) && same(&hmac_hex(&text, key), signature) {
        Verdict::Genuine
    } else {
        Verdict::Modified
    }
}

/// The report's hash (used for the chain), or "" if it has none.
pub fn report_hash(sealed: &Value) -> String {
    sealed["integrity"]["hash"].as_str().unwrap_or("").to_string()
}

/// Signs plain text (used for the SQL export): the last line holds the signature.
pub fn sign_text(body: &str, key: &[u8]) -> String {
    format!("{body}\n-- molina-signature: {} {}\n", sha256_hex(body), hmac_hex(body, key))
}

/// Checks text made by `sign_text`.
pub fn verify_text(signed: &str, key: &[u8]) -> Verdict {
    let Some(pos) = signed.rfind("\n-- molina-signature: ") else { return Verdict::Unsigned };
    let body = &signed[..pos];
    let tail = signed[pos + "\n-- molina-signature: ".len()..].trim();
    let mut parts = tail.split_whitespace();
    let (Some(hash), Some(sig)) = (parts.next(), parts.next()) else { return Verdict::Unsigned };
    if same(&sha256_hex(body), hash) && same(&hmac_hex(body, key), sig) {
        Verdict::Genuine
    } else {
        Verdict::Modified
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // This exact vector is also tested in the VS Code extension (src/integrity.test.ts),
    // so both programs must agree on the hash and signature.
    #[test]
    fn matches_the_shared_test_vector() {
        let value: Value = serde_json::from_str(r#"{"workspace":"demo","segments":[{"path":"a.py","start":1,"end":3,"origin":"typed"}],"n":5}"#).unwrap();
        let text = canonical(&value);
        assert_eq!(sha256_hex(&text), "09226a02156927a672d8dc85b23cc6b536c84e5f4b04d153d5aac512f28d3947");
        assert_eq!(hmac_hex(&text, &[0u8; 32]), "a7952b823272e6fd08addfbb663430ca0ab63013164410f877cf48543674e6c4");
    }

    #[test]
    fn sealed_reports_verify() {
        let key = [7u8; 32];
        let sealed = seal(json!({"a": 1, "b": [1, 2]}), &key, "2026-12-01 10:00", "");
        assert_eq!(verify(&sealed, &key), Verdict::Genuine);
    }

    #[test]
    fn any_edit_is_detected() {
        let key = [7u8; 32];
        let mut sealed = seal(json!({"minutes": 10}), &key, "t", "");
        sealed["minutes"] = json!(500);
        assert_eq!(verify(&sealed, &key), Verdict::Modified);
    }

    #[test]
    fn a_wrong_key_is_detected_and_missing_block_is_unsigned() {
        let sealed = seal(json!({"x": 1}), &[1u8; 32], "t", "");
        assert_eq!(verify(&sealed, &[2u8; 32]), Verdict::Modified);
        assert_eq!(verify(&json!({"x": 1}), &[1u8; 32]), Verdict::Unsigned);
    }

    #[test]
    fn signed_text_detects_changes() {
        let key = [3u8; 32];
        let signed = sign_text("INSERT INTO t VALUES (1);", &key);
        assert_eq!(verify_text(&signed, &key), Verdict::Genuine);
        assert_eq!(verify_text(&signed.replace("(1)", "(2)"), &key), Verdict::Modified);
        assert_eq!(verify_text("plain", &key), Verdict::Unsigned);
    }

    /// Checks a report made by the VS Code extension (run by hand:
    /// MOLINA_CROSS_CHECK=/path/sealed.json cargo test cross_check -- --ignored).
    #[test]
    #[ignore]
    fn cross_check_with_the_extension() {
        let path = std::env::var("MOLINA_CROSS_CHECK").expect("set MOLINA_CROSS_CHECK");
        let value: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(verify(&value, &[0u8; 32]), Verdict::Genuine);
    }
}
