use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::{EngineError, Result};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitStatus {
    pub branch: String,
    pub dirty: bool,
    pub files: Vec<GitFile>,
    pub available: bool,
    pub remote: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitFile {
    pub path: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitCommit {
    pub hash: String,
    pub author: String,
    pub date: String,
    pub subject: String,
}

fn git(root: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|err| EngineError::msg(format!("git indisponível: {err}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        return Err(EngineError::msg(if detail.is_empty() {
            "comando git falhou".into()
        } else {
            detail
        }));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub fn is_repo_root(root: &Path) -> bool {
    root.join(".git").exists()
}

/// Reads the checked-out branch from `.git/HEAD` without spawning git.
pub fn head_branch(root: &Path) -> Option<String> {
    let dot_git = root.join(".git");
    let git_dir = if dot_git.is_file() {
        let link = std::fs::read_to_string(&dot_git).ok()?;
        root.join(link.trim().strip_prefix("gitdir:")?.trim())
    } else {
        dot_git
    };
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    match head.strip_prefix("ref:") {
        // reftable repositories keep a placeholder here.
        Some(target) => target
            .trim()
            .strip_prefix("refs/heads/")
            .filter(|name| !name.is_empty() && *name != ".invalid")
            .map(str::to_string),
        None => (!head.is_empty()).then(|| "HEAD".to_string()),
    }
}

pub fn status(root: &Path) -> GitStatus {
    if !is_repo_root(root) {
        return GitStatus {
            branch: "no-git".into(),
            dirty: false,
            files: Vec::new(),
            available: false,
            remote: None,
        };
    }
    let branch = git(root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "main".into());
    let porcelain = git(root, &["status", "--porcelain", "-uall"]).unwrap_or_default();
    let files = porcelain
        .lines()
        .filter(|line| line.len() >= 3)
        .map(|line| GitFile {
            status: line[..2].trim().to_string(),
            path: clean_path(&line[3..]),
        })
        .collect::<Vec<_>>();
    let remote = git(root, &["remote", "get-url", "origin"])
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    GitStatus {
        dirty: !files.is_empty(),
        available: true,
        branch,
        files,
        remote,
    }
}

pub fn push(root: &Path) -> Result<String> {
    if !is_repo_root(root) {
        return Err(EngineError::msg("este projeto ainda não tem repositório git"));
    }
    git(root, &["push", "-u", "origin", "HEAD"])
}

fn clean_path(raw: &str) -> String {
    let raw = raw.trim();
    let target = raw.rsplit(" -> ").next().unwrap_or(raw);
    target.trim().trim_matches('"').to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitChange {
    pub path: String,
    pub status: String,
    pub additions: usize,
    pub deletions: usize,
    pub patch: String,
}

/// Runs git and returns stdout even when the exit code is non-zero
/// (`git diff --no-index` exits with 1 when files differ).
fn git_lenient(root: &Path, args: &[&str]) -> String {
    Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).to_string())
        .unwrap_or_default()
}

const MAX_PATCH_BYTES: usize = 200_000;

fn limit_patch(mut patch: String) -> String {
    if patch.len() > MAX_PATCH_BYTES {
        let mut cut = MAX_PATCH_BYTES;
        while !patch.is_char_boundary(cut) {
            cut -= 1;
        }
        patch.truncate(cut);
        patch.push_str("\n… diff truncado …\n");
    }
    patch
}

fn count_patch(patch: &str) -> (usize, usize) {
    let mut added = 0;
    let mut removed = 0;
    for line in patch.lines() {
        if line.starts_with("+++") || line.starts_with("---") {
            continue;
        }
        if line.starts_with('+') {
            added += 1;
        } else if line.starts_with('-') {
            removed += 1;
        }
    }
    (added, removed)
}

/// Every changed file (tracked and untracked) with its own patch.
pub fn changes(root: &Path) -> Vec<GitChange> {
    let current = status(root);
    if !current.available {
        return Vec::new();
    }
    let has_head = git(root, &["rev-parse", "--verify", "HEAD"]).is_ok();
    current
        .files
        .into_iter()
        .map(|file| {
            let untracked = file.status == "??" || (!has_head && file.status.starts_with('A'));
            let patch = if untracked || !has_head {
                git_lenient(
                    root,
                    &["diff", "--no-index", "--no-color", "--", "/dev/null", &file.path],
                )
            } else {
                git_lenient(root, &["diff", "HEAD", "--no-color", "--", &file.path])
            };
            let (additions, deletions) = count_patch(&patch);
            GitChange {
                status: if untracked { "A".into() } else { file.status },
                path: file.path,
                additions,
                deletions,
                patch: limit_patch(patch),
            }
        })
        .collect()
}

pub fn diff(root: &Path) -> Result<String> {
    Ok(changes(root)
        .iter()
        .map(|change| change.patch.as_str())
        .collect::<Vec<_>>()
        .join("\n"))
}

pub fn log(root: &Path, limit: usize) -> Result<Vec<GitCommit>> {
    let raw = git(
        root,
        &[
            "log",
            &format!("-n{limit}"),
            "--pretty=format:%h%x09%an%x09%ad%x09%s",
            "--date=short",
        ],
    )?;
    Ok(raw
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(4, '\t');
            Some(GitCommit {
                hash: parts.next()?.to_string(),
                author: parts.next()?.to_string(),
                date: parts.next()?.to_string(),
                subject: parts.next()?.to_string(),
            })
        })
        .collect())
}

pub fn commit(root: &Path, message: &str) -> Result<String> {
    if message.trim().is_empty() {
        return Err(EngineError::msg("mensagem de commit vazia"));
    }
    if !is_repo_root(root) {
        return Err(EngineError::msg("este projeto ainda não tem repositório git"));
    }
    git(root, &["add", "-A"])?;
    if !status(root).dirty {
        return Err(EngineError::msg("não há alterações para commit"));
    }
    git(root, &["commit", "-m", message])?;
    Ok(status(root).branch)
}

pub fn init_if_needed(root: &Path) -> Result<()> {
    if is_repo_root(root) {
        return Ok(());
    }
    git(root, &["init"])?;
    if git(root, &["config", "user.name"]).is_err() {
        let _ = git(root, &["config", "user.name", "StillkCode"]);
        let _ = git(root, &["config", "user.email", "stillk@local"]);
    }
    Ok(())
}
