use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::error::{EngineError, Result};
use crate::paths::{rel_from_root, resolve_under};

const SKIP: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    ".venv",
    "__pycache__",
    ".stillk",
    "dist",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileNode {
    pub name: String,
    pub path: String,
    pub kind: String,
    pub language: Option<String>,
    pub children: Vec<FileNode>,
}

pub fn language_for(path: &str) -> Option<String> {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let lang = match ext.as_str() {
        "py" => "python",
        "r" => "r",
        "jl" => "julia",
        "rs" => "rust",
        "ts" | "tsx" => "typescript",
        "js" | "jsx" => "javascript",
        "json" | "ipynb" => "json",
        "md" => "markdown",
        "toml" => "toml",
        "yml" | "yaml" => "yaml",
        "csv" => "csv",
        "sql" => "sql",
        _ => return None,
    };
    Some(lang.into())
}

pub fn tree(root: &Path, rel: &str, depth: usize) -> Result<FileNode> {
    let root_canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let start = resolve_under(&root_canon, rel)?;
    if !start.exists() {
        return Err(EngineError::msg("caminho não encontrado"));
    }
    Ok(build_node(&root_canon, &start, depth))
}

fn build_node(root: &Path, path: &Path, depth: usize) -> FileNode {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| root.display().to_string());
    let rel = rel_from_root(root, path);
    if path.is_file() {
        return FileNode {
            name,
            path: rel.clone(),
            kind: "file".into(),
            language: language_for(&rel),
            children: vec![],
        };
    }
    let mut children = Vec::new();
    if depth > 0 {
        if let Ok(entries) = fs::read_dir(path) {
            let mut items: Vec<_> = entries.filter_map(|e| e.ok()).collect();
            items.sort_by_key(|e| {
                (
                    !e.path().is_dir(),
                    e.file_name().to_string_lossy().to_lowercase(),
                )
            });
            for entry in items {
                let child_name = entry.file_name().to_string_lossy().to_string();
                if SKIP.contains(&child_name.as_str()) || child_name.starts_with('.') {
                    continue;
                }
                children.push(build_node(root, &entry.path(), depth - 1));
            }
        }
    }
    FileNode {
        name,
        path: rel,
        kind: "dir".into(),
        language: None,
        children,
    }
}

pub fn read_text(root: &Path, rel: &str) -> Result<String> {
    let path = resolve_under(root, rel)?;
    if !path.is_file() {
        return Err(EngineError::msg("arquivo não encontrado"));
    }
    let meta = fs::metadata(&path)?;
    if meta.len() > 2_000_000 {
        return Err(EngineError::msg("arquivo grande demais para o editor"));
    }
    let bytes = fs::read(path)?;
    if bytes.contains(&0) {
        return Err(EngineError::msg("arquivo binário não pode ser aberto no editor"));
    }
    String::from_utf8(bytes)
        .map_err(|_| EngineError::msg("arquivo binário não pode ser aberto no editor"))
}

pub fn is_binary_error(err: &EngineError) -> bool {
    err.to_string().contains("arquivo binário")
}

pub fn write_text(root: &Path, rel: &str, content: &str) -> Result<()> {
    let path = resolve_under(root, rel)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)?;
    Ok(())
}

pub fn create_entry(root: &Path, rel: &str, kind: &str) -> Result<()> {
    let path = resolve_under(root, rel)?;
    if path.exists() {
        return Err(EngineError::msg("já existe"));
    }
    if kind == "dir" {
        fs::create_dir_all(path)?;
    } else {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, "")?;
    }
    Ok(())
}

pub fn delete_entry(root: &Path, rel: &str) -> Result<()> {
    let path = resolve_under(root, rel)?;
    if path.is_dir() {
        fs::remove_dir_all(path)?;
    } else if path.is_file() {
        fs::remove_file(path)?;
    } else {
        return Err(EngineError::msg("caminho não encontrado"));
    }
    Ok(())
}

pub fn list_by_ext(root: &Path, exts: &[&str]) -> Result<Vec<String>> {
    let root_canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut out = Vec::new();
    for entry in WalkDir::new(&root_canon).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = rel_from_root(&root_canon, entry.path());
        if rel.split('/').any(|part| SKIP.contains(&part) || part.starts_with('.')) {
            continue;
        }
        let ext = entry
            .path()
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if exts.iter().any(|wanted| *wanted == ext) {
            out.push(rel);
        }
    }
    out.sort();
    Ok(out)
}
