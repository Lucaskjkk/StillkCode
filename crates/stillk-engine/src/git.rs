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
        return Err(EngineError::msg(if stderr.is_empty() {
            "comando git falhou".into()
        } else {
            stderr
        }));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub fn status(root: &Path) -> GitStatus {
    let branch = git(root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "sem-git".into());
    let porcelain = git(root, &["status", "--porcelain"]).unwrap_or_default();
    let files = porcelain
        .lines()
        .filter(|line| line.len() >= 3)
        .map(|line| GitFile {
            status: line[..2].trim().to_string(),
            path: line[3..].trim().to_string(),
        })
        .collect::<Vec<_>>();
    GitStatus {
        dirty: !files.is_empty(),
        available: branch != "sem-git",
        branch,
        files,
    }
}

pub fn diff(root: &Path) -> Result<String> {
    git(root, &["diff", "--stat", "HEAD"])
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
    git(root, &["add", "-A"])?;
    git(root, &["commit", "-m", message])?;
    Ok(status(root).branch)
}

pub fn init_if_needed(root: &Path) -> Result<()> {
    if root.join(".git").exists() {
        return Ok(());
    }
    git(root, &["init"])?;
    Ok(())
}
