//! ai.rs - optional AI helpers that run on YOUR computer (free).
//!
//! StudyFetch uses a paid cloud AI. Molina can use Ollama instead: a free
//! program that runs a language model locally, so nothing leaves your
//! computer and nothing costs money.
//!   Install:  curl -fsSL https://ollama.com/install.sh | sh
//!   Model:    ollama pull llama3.2
//! If Ollama is not running, the rest of Molina works the same.

use crate::reviewer::host_command;
use serde_json::{json, Value};

/// Default address of Ollama and default model.
pub const DEFAULT_URL: &str = "http://localhost:11434";
pub const DEFAULT_MODEL: &str = "llama3.2";

/// Asks the model something and returns its answer. Run this in a background thread.
pub fn ask(url: &str, model: &str, prompt: &str) -> Result<String, String> {
    let body = json!({ "model": model, "prompt": prompt, "stream": false }).to_string();
    let out = host_command("curl")
        .args(["-sS", "--max-time", "180", "-H", "Content-Type: application/json", "-d", &body, &format!("{}/api/generate", url.trim_end_matches('/'))])
        .output()
        .map_err(|_| "Could not run curl.".to_string())?;
    if !out.status.success() {
        return Err("Could not reach Ollama. Is it running? (ollama serve)".to_string());
    }
    let value: Value = serde_json::from_slice(&out.stdout).map_err(|_| "Ollama sent an answer Molina could not read.".to_string())?;
    if let Some(error) = value.get("error").and_then(|e| e.as_str()) {
        return Err(format!("Ollama says: {error}. Try: ollama pull {model}"));
    }
    value.get("response").and_then(|r| r.as_str()).map(|s| s.trim().to_string()).ok_or_else(|| "Ollama sent an empty answer.".to_string())
}

/// The prompt that asks for flashcards from your notes.
pub fn cards_prompt(notes: &str, count: usize) -> String {
    format!(
        "Make {count} flashcards from the study notes below. Write ONE card per line in exactly this form:\n\
         Q: question ||| A: short answer\n\
         No numbering, no extra text.\n\nNOTES:\n{notes}"
    )
}

/// Reads cards from the model's answer. Accepts "Q: x ||| A: y", "x ||| y" and "Q: x | A: y".
pub fn parse_cards(answer: &str) -> Vec<(String, String)> {
    answer
        .lines()
        .filter_map(|line| {
            let line = line.trim().trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ')' || c == '-' || c == '*' || c == ' ');
            let (q, a) = line.split_once("|||").or_else(|| line.split_once(" | "))?;
            let q = q.trim().trim_start_matches("Q:").trim_start_matches("Question:").trim();
            let a = a.trim().trim_start_matches("A:").trim_start_matches("Answer:").trim();
            (!q.is_empty() && !a.is_empty()).then(|| (q.to_string(), a.to_string()))
        })
        .collect()
}

/// The prompt for a short summary.
pub fn summary_prompt(notes: &str) -> String {
    format!("Summarize these study notes in at most 8 short bullet points for a beginner programmer:\n\n{notes}")
}

/// The prompt for the tutor: answers only from your notes.
pub fn tutor_prompt(notes: &str, question: &str) -> String {
    format!("You are a patient programming tutor. Answer using only the notes below. If the notes do not contain the answer, say so and give a short hint.\n\nNOTES:\n{notes}\n\nQUESTION: {question}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_requested_format() {
        let answer = "Q: What is ownership? ||| A: Each value has one owner\n2. Q: What is a Vec? ||| A: A growable array\nrandom chatter";
        let cards = parse_cards(answer);
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0], ("What is ownership?".to_string(), "Each value has one owner".to_string()));
        assert_eq!(cards[1].0, "What is a Vec?");
    }

    #[test]
    fn reads_looser_formats() {
        assert_eq!(parse_cards("- Q: x | A: y").len(), 1);
        assert!(parse_cards("nothing useful here").is_empty());
    }

    #[test]
    fn prompts_contain_the_notes() {
        assert!(cards_prompt("my notes", 5).contains("my notes"));
        assert!(tutor_prompt("n", "why?").contains("QUESTION: why?"));
    }
}
