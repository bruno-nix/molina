//! repomap.rs - shows the structure of a GitHub repository.
//!
//! An idea from OpenFlowKit ("paste a repo, see its map"). You type
//! `owner/repo`, Molina downloads it (shallow, files only), and draws the
//! folder tree as text. It can also make Mermaid text, which GitHub draws
//! as a diagram inside a README.

use crate::reviewer::host_command;
use std::process::Command;

/// One folder or file.
pub struct Node {
    pub name: String,
    pub is_dir: bool,
    pub children: Vec<Node>,
}

/// Accepts `owner/repo`, `https://github.com/owner/repo` and `.git` endings.
/// Returns (owner, repo).
pub fn parse_repo(input: &str) -> Option<(String, String)> {
    let mut text = input.trim().trim_end_matches('/').trim_end_matches(".git");
    for prefix in ["https://github.com/", "http://github.com/", "github.com/", "git@github.com:"] {
        if let Some(rest) = text.strip_prefix(prefix) {
            text = rest;
        }
    }
    let mut parts = text.split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    if ok(owner) && ok(repo) && parts.next().is_none() {
        Some((owner.to_string(), repo.to_string()))
    } else {
        None
    }
}

/// Downloads the repo (shallow) and returns the list of its files.
/// Runs git, so call it from a background thread.
pub fn list_files(owner: &str, repo: &str) -> Result<Vec<String>, String> {
    let tmp = std::env::temp_dir().join(format!("molina-map-{owner}-{repo}"));
    let _ = std::fs::remove_dir_all(&tmp);

    let url = format!("https://github.com/{owner}/{repo}.git");
    let clone = host_command("timeout")
        .args(["60", "git", "clone", "--depth", "1", &url])
        .arg(&tmp)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| e.to_string())?;
    if !clone.status.success() {
        return Err(format!("Could not download {owner}/{repo}. Is it public and spelled correctly?"));
    }

    // `git ls-files` lists every file git knows about, without the .git folder.
    let listing = Command::new("git")
        .arg("-C")
        .arg(&tmp)
        .arg("ls-files")
        .output()
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&tmp);

    Ok(String::from_utf8_lossy(&listing.stdout)
        .lines()
        .map(|l| l.to_string())
        .collect())
}

/// Builds a tree from paths like "src/main.rs".
pub fn build(paths: &[String], root_name: &str) -> Node {
    let mut root = Node { name: root_name.to_string(), is_dir: true, children: Vec::new() };
    for path in paths {
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let mut node = &mut root;
        for (i, part) in parts.iter().enumerate() {
            let is_last = i == parts.len() - 1;
            // Find the child, or create it.
            let position = match node.children.iter().position(|c| c.name == *part) {
                Some(p) => p,
                None => {
                    node.children.push(Node { name: part.to_string(), is_dir: !is_last, children: Vec::new() });
                    node.children.len() - 1
                }
            };
            node = &mut node.children[position];
        }
    }
    sort(&mut root);
    root
}

/// Folders first, then files, each alphabetical.
fn sort(node: &mut Node) {
    node.children.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.cmp(&b.name)));
    for child in node.children.iter_mut() {
        sort(child);
    }
}

/// Counts the files inside a node.
pub fn count_files(node: &Node) -> usize {
    if node.is_dir {
        node.children.iter().map(count_files).sum()
    } else {
        1
    }
}

/// The tree as text with branch lines, like the `tree` command.
pub fn to_text(root: &Node, max_lines: usize) -> String {
    let mut lines = vec![format!("{}/", root.name)];
    fn walk(node: &Node, prefix: &str, lines: &mut Vec<String>, max: usize) {
        for (i, child) in node.children.iter().enumerate() {
            if lines.len() >= max {
                return;
            }
            let last = i == node.children.len() - 1;
            let slash = if child.is_dir { "/" } else { "" };
            lines.push(format!("{prefix}{}{}{slash}", if last { "└── " } else { "├── " }, child.name));
            if child.is_dir {
                walk(child, &format!("{prefix}{}", if last { "    " } else { "│   " }), lines, max);
            }
        }
    }
    walk(root, "", &mut lines, max_lines);
    if lines.len() >= max_lines {
        lines.push("... (more files not shown)".to_string());
    }
    lines.join("\n")
}

/// Mermaid flowchart text (paste it into a README inside a ```mermaid block).
pub fn to_mermaid(root: &Node, max_nodes: usize) -> String {
    let clean = |s: &str| s.replace(['"', '[', ']', '(', ')'], "");
    let mut out = vec!["flowchart LR".to_string(), format!("  n0((\"{}\"))", clean(&root.name))];
    let mut counter = 0usize;
    let mut hidden = 0usize;

    fn walk(node: &Node, id: usize, counter: &mut usize, hidden: &mut usize, max: usize, out: &mut Vec<String>, clean: &dyn Fn(&str) -> String) {
        for child in &node.children {
            if *counter >= max {
                *hidden += count_files(child).max(1);
                continue;
            }
            *counter += 1;
            let child_id = *counter;
            if child.is_dir {
                out.push(format!("  n{child_id}(\"{}/\")", clean(&child.name)));
            } else {
                out.push(format!("  n{child_id}[\"{}\"]", clean(&child.name)));
            }
            out.push(format!("  n{id} --> n{child_id}"));
            if child.is_dir {
                walk(child, child_id, counter, hidden, max, out, clean);
            }
        }
    }
    walk(root, 0, &mut counter, &mut hidden, max_nodes, &mut out, &clean);
    if hidden > 0 {
        out.push(format!("  more[\"... {hidden} more files\"]"));
        out.push("  n0 -.-> more".to_string());
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Node {
        let files: Vec<String> = ["src/main.rs", "src/ui/a.rs", "README.md", "tests/t.rs"].iter().map(|s| s.to_string()).collect();
        build(&files, "demo")
    }

    #[test]
    fn parses_repo_names() {
        assert_eq!(parse_repo("bruno-nix/molina"), Some(("bruno-nix".into(), "molina".into())));
        assert_eq!(parse_repo("https://github.com/bruno-nix/molina.git"), Some(("bruno-nix".into(), "molina".into())));
        assert_eq!(parse_repo("https://github.com/bruno-nix/molina/"), Some(("bruno-nix".into(), "molina".into())));
        assert_eq!(parse_repo("just-one-word"), None);
        assert_eq!(parse_repo("a/b/c"), None);
        assert_eq!(parse_repo("bad name/x"), None);
    }

    #[test]
    fn folders_come_first() {
        let root = sample();
        let names: Vec<&str> = root.children.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["src", "tests", "README.md"]);
        assert_eq!(count_files(&root), 4);
    }

    #[test]
    fn text_has_branches() {
        let text = to_text(&sample(), 100);
        assert!(text.starts_with("demo/"));
        assert!(text.contains("├── src/"));
        assert!(text.contains("└── README.md"));
    }

    #[test]
    fn mermaid_is_limited() {
        let m = to_mermaid(&sample(), 100);
        assert!(m.starts_with("flowchart LR"));
        assert!(m.contains("[\"main.rs\"]"));
        let small = to_mermaid(&sample(), 2);
        assert!(small.contains("more files"));
    }
}
