use std::fs;
use std::path::Path;

use stillk_engine::dataset;
use stillk_engine::files;
use stillk_engine::git;
use stillk_engine::paths::display_path;
use stillk_engine::{EngineError, Result};

use crate::providers::ChatTurn;

const FILE_LIMIT: usize = 80;
const EXCERPT_FILES: usize = 4;
const EXCERPT_CHARS: usize = 1800;

pub fn project_context(root: &Path) -> String {
    let mut out = String::new();
    out.push_str(&format!("Project path: {}\n", display_path(root)));
    let status = git::status(root);
    if status.available {
        out.push_str(&format!(
            "Git branch: {}{}\n",
            status.branch,
            if status.dirty { " (dirty)" } else { "" }
        ));
        if !status.files.is_empty() {
            out.push_str("Changed files:\n");
            for file in status.files.iter().take(30) {
                out.push_str(&format!("- {} {}\n", file.status, file.path));
            }
        }
    } else {
        out.push_str("Git: not a repository\n");
    }

    let listed = list_project_files(root);
    out.push_str("Files:\n");
    for path in listed.iter().take(FILE_LIMIT) {
        out.push_str(&format!("- {path}\n"));
    }

    if let Ok(datasets) = dataset::list_datasets(root) {
        if !datasets.is_empty() {
            out.push_str("Datasets:\n");
            for path in datasets.iter().take(8) {
                out.push_str(&format!("- {path}\n"));
            }
        }
    }

    let mut excerpts = 0;
    for rel in &listed {
        if excerpts >= EXCERPT_FILES {
            break;
        }
        if !is_source(rel) {
            continue;
        }
        let Ok(text) = fs::read_to_string(root.join(rel)) else {
            continue;
        };
        let excerpt: String = text.chars().take(EXCERPT_CHARS).collect();
        out.push_str(&format!("\n--- {rel} ---\n{excerpt}\n"));
        excerpts += 1;
    }
    out
}

pub fn chat_messages(context: &str, history: &[(String, String)], question: &str) -> Vec<ChatTurn> {
    let mut messages = vec![ChatTurn {
        role: "system".into(),
        text: format!(
            "You are the StillkCode agent for the open project. Use the project context. Answer in the user's language.\n\n{context}"
        ),
    }];
    for (role, text) in history {
        if role == "user" || role == "assistant" {
            messages.push(ChatTurn {
                role: role.clone(),
                text: text.clone(),
            });
        }
    }
    messages.push(ChatTurn {
        role: "user".into(),
        text: question.to_string(),
    });
    messages
}

pub fn agent_messages(context: &str, task: &str) -> Vec<ChatTurn> {
    vec![
        ChatTurn {
            role: "system".into(),
            text: format!(
                "You are one StillkCode agent working on a single feature in the open project. Other agents may be working on other features at the same time. Stay inside this feature.\n\
                 Reply with a short summary of what you did.\n\
                 If the feature needs file changes, write each file in full with this exact block:\n\
                 *** Begin File: relative/path\n\
                 file contents\n\
                 *** End File\n\
                 Use paths relative to the project root. Do not write outside the project.\n\n{context}"
            ),
        },
        ChatTurn {
            role: "user".into(),
            text: task.to_string(),
        },
    ]
}

pub fn parse_file_edits(text: &str) -> Result<Vec<(String, String)>> {
    let mut edits = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("*** Begin File:") {
        let after = &rest[start + "*** Begin File:".len()..];
        let Some(line_end) = after.find('\n') else {
            return Err(EngineError::msg("bloco de arquivo incompleto"));
        };
        let path = after[..line_end].trim().to_string();
        let body = &after[line_end + 1..];
        let Some(end) = body.find("*** End File") else {
            return Err(EngineError::msg("bloco de arquivo incompleto"));
        };
        let content = body[..end].trim_end_matches('\n').to_string();
        if path.is_empty() {
            return Err(EngineError::msg("caminho de arquivo vazio"));
        }
        edits.push((path, format!("{content}\n")));
        rest = &body[end + "*** End File".len()..];
    }
    Ok(edits)
}

pub fn apply_file_edits(root: &Path, edits: &[(String, String)]) -> Result<Vec<String>> {
    let mut written = Vec::new();
    for (rel, content) in edits {
        files::write_text(root, rel, content)?;
        written.push(rel.replace('\\', "/"));
    }
    Ok(written)
}

pub fn visible_reply(text: &str, files: &[String]) -> String {
    let mut visible = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("*** Begin File:") {
        visible.push_str(&rest[..start]);
        let after = &rest[start..];
        if let Some(end) = after.find("*** End File") {
            rest = &after[end + "*** End File".len()..];
        } else {
            rest = "";
            break;
        }
    }
    visible.push_str(rest);
    let visible = visible.trim().to_string();
    if files.is_empty() {
        return if visible.is_empty() {
            text.trim().to_string()
        } else {
            visible
        };
    }
    let wrote = format!("Wrote: {}", files.join(", "));
    if visible.is_empty() {
        wrote
    } else {
        format!("{visible}\n\n{wrote}")
    }
}

fn list_project_files(root: &Path) -> Vec<String> {
    let root_canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut out = Vec::new();
    collect_files(&root_canon, &root_canon, &mut out);
    out.sort();
    out
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    if out.len() >= FILE_LIMIT {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(|entry| entry.ok()) {
        if out.len() >= FILE_LIMIT {
            return;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.')
            || matches!(
                name.as_str(),
                "node_modules" | "target" | ".venv" | "__pycache__" | "dist"
            )
        {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, out);
        } else if path.is_file() {
            out.push(stillk_engine::paths::rel_from_root(root, &path));
        }
    }
}

fn is_source(path: &str) -> bool {
    matches!(
        Path::new(path)
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "py" | "md" | "rs" | "ts" | "tsx" | "js" | "json" | "toml" | "txt"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_hides_file_blocks() {
        let text = "Added the metric.\n*** Begin File: notes/feature.md\nhello\n*** End File\n";
        let edits = parse_file_edits(text).unwrap();
        assert_eq!(edits[0].0, "notes/feature.md");
        assert_eq!(edits[0].1, "hello\n");
        let visible = visible_reply(text, &["notes/feature.md".into()]);
        assert!(visible.contains("Added the metric."));
        assert!(visible.contains("Wrote: notes/feature.md"));
        assert!(!visible.contains("Begin File"));
    }

    #[test]
    fn rejects_parent_paths() {
        let dir = std::env::temp_dir().join(format!(
            "stillk-agent-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let _ = fs::create_dir_all(&dir);
        let err =
            apply_file_edits(&dir, &[("../outside.txt".into(), "nope\n".into())]).unwrap_err();
        let _ = fs::remove_dir_all(&dir);
        assert!(err.to_string().contains("fora") || err.to_string().contains("workspace"));
    }

    #[test]
    fn rejects_git_metadata_writes() {
        let dir = std::env::temp_dir().join(format!(
            "stillk-agent-git-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let _ = fs::create_dir_all(dir.join(".git"));
        let err = apply_file_edits(&dir, &[(".git/config".into(), "nope\n".into())]).unwrap_err();
        let _ = fs::remove_dir_all(&dir);
        assert!(err.to_string().contains("git"));
    }
}
