use std::fs;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::error::{EngineError, Result};
use crate::paths::{rel_from_root, resolve_under};

const SNIFF_LIMIT: usize = 8_192;
const PREVIEW_LIMIT: usize = 512_000;
const FULL_EDIT_LIMIT: u64 = 5_000_000;
const TEXT_READ_LIMIT: u64 = 25_000_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileContent {
    pub path: String,
    pub content: String,
    pub language: Option<String>,
    pub binary: bool,
    pub truncated: bool,
    pub size: u64,
}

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

fn is_binary_chunk(chunk: &[u8], has_more: bool) -> bool {
    if chunk.contains(&0) {
        return true;
    }
    match std::str::from_utf8(chunk) {
        Ok(_) => false,
        Err(err) => !(has_more && err.error_len().is_none()),
    }
}

pub fn read_for_editor(root: &Path, rel: &str) -> Result<FileContent> {
    let path = resolve_under(root, rel)?;
    if !path.is_file() {
        return Err(EngineError::msg("arquivo não encontrado"));
    }
    let size = fs::metadata(&path)?.len();
    let mut sniff = Vec::with_capacity(SNIFF_LIMIT.min(size as usize));
    fs::File::open(&path)?
        .take(SNIFF_LIMIT as u64)
        .read_to_end(&mut sniff)?;
    if is_binary_chunk(&sniff, size > sniff.len() as u64) {
        return Ok(FileContent {
            path: rel.to_string(),
            content: String::new(),
            language: None,
            binary: true,
            truncated: false,
            size,
        });
    }
    if size <= FULL_EDIT_LIMIT {
        let bytes = fs::read(&path)?;
        if bytes.contains(&0) {
            return Ok(FileContent {
                path: rel.to_string(),
                content: String::new(),
                language: None,
                binary: true,
                truncated: false,
                size,
            });
        }
        return match String::from_utf8(bytes) {
            Ok(content) => Ok(FileContent {
                path: rel.to_string(),
                content,
                language: language_for(rel),
                binary: false,
                truncated: false,
                size,
            }),
            Err(_) => Ok(FileContent {
                path: rel.to_string(),
                content: String::new(),
                language: None,
                binary: true,
                truncated: false,
                size,
            }),
        };
    }
    let mut buf = Vec::with_capacity(PREVIEW_LIMIT);
    fs::File::open(&path)?
        .take(PREVIEW_LIMIT as u64)
        .read_to_end(&mut buf)?;
    if buf.contains(&0) {
        return Ok(FileContent {
            path: rel.to_string(),
            content: String::new(),
            language: None,
            binary: true,
            truncated: false,
            size,
        });
    }
    let valid = match std::str::from_utf8(&buf) {
        Ok(s) => s,
        Err(err) if err.error_len().is_none() => {
            std::str::from_utf8(&buf[..err.valid_up_to()]).unwrap_or("")
        }
        Err(_) => {
            return Ok(FileContent {
                path: rel.to_string(),
                content: String::new(),
                language: None,
                binary: true,
                truncated: false,
                size,
            });
        }
    };
    let trimmed = match valid.rfind('\n') {
        Some(pos) if pos > valid.len() / 2 => &valid[..=pos],
        _ => valid,
    };
    Ok(FileContent {
        path: rel.to_string(),
        content: trimmed.to_string(),
        language: language_for(rel),
        binary: false,
        truncated: true,
        size,
    })
}

pub fn read_text(root: &Path, rel: &str) -> Result<String> {
    let path = resolve_under(root, rel)?;
    if !path.is_file() {
        return Err(EngineError::msg("arquivo não encontrado"));
    }
    let meta = fs::metadata(&path)?;
    if meta.len() > TEXT_READ_LIMIT {
        return Err(EngineError::msg("arquivo grande demais para o editor"));
    }
    let bytes = fs::read(path)?;
    if bytes.contains(&0) {
        return Err(EngineError::msg(
            "arquivo binário não pode ser aberto no editor",
        ));
    }
    String::from_utf8(bytes)
        .map_err(|_| EngineError::msg("arquivo binário não pode ser aberto no editor"))
}

fn require_workspace_entry(root: &Path, rel: &str) -> Result<std::path::PathBuf> {
    if rel.trim().is_empty() {
        return Err(EngineError::msg("informe o caminho do arquivo"));
    }
    let path = resolve_under(root, rel)?;
    let root_canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    if path == root_canon || path == root {
        return Err(EngineError::msg(
            "não é possível alterar a pasta do projeto",
        ));
    }
    if path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case(".git"))
        || path.starts_with(root_canon.join(".git"))
        || path.starts_with(root.join(".git"))
    {
        return Err(EngineError::msg("não é possível alterar o repositório git"));
    }
    Ok(path)
}

pub fn write_text(root: &Path, rel: &str, content: &str) -> Result<()> {
    let path = require_workspace_entry(root, rel)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)?;
    Ok(())
}

pub fn create_entry(root: &Path, rel: &str, kind: &str) -> Result<()> {
    let path = require_workspace_entry(root, rel)?;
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
    let path = require_workspace_entry(root, rel)?;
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
        if rel
            .split('/')
            .any(|part| SKIP.contains(&part) || part.starts_with('.'))
        {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "stillk-files-test-{}-{}-{name}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_small_utf8_text() {
        let dir = temp_dir("small-text");
        fs::write(dir.join("hello.py"), "print('olá')\n").unwrap();
        let file = read_for_editor(&dir, "hello.py").unwrap();
        let _ = fs::remove_dir_all(&dir);
        assert!(!file.binary);
        assert!(!file.truncated);
        assert_eq!(file.content, "print('olá')\n");
        assert_eq!(file.language.as_deref(), Some("python"));
    }

    #[test]
    fn previews_large_utf8_text() {
        let dir = temp_dir("large-text");
        let chunk = "olá mundo\n";
        let repeats = (5_200_000 / chunk.len()) + 1;
        let payload = chunk.repeat(repeats);
        fs::write(dir.join("big.sql"), &payload).unwrap();
        let file = read_for_editor(&dir, "big.sql").unwrap();
        let _ = fs::remove_dir_all(&dir);
        assert!(!file.binary);
        assert!(file.truncated);
        assert!(file.size > FULL_EDIT_LIMIT);
        assert!(file.content.len() <= PREVIEW_LIMIT);
        assert!(file.content.ends_with('\n'));
    }

    #[test]
    fn detects_large_binary() {
        let dir = temp_dir("large-bin");
        let payload = vec![0u8; 5_200_000];
        fs::write(dir.join("model.joblib"), &payload).unwrap();
        let file = read_for_editor(&dir, "model.joblib").unwrap();
        let _ = fs::remove_dir_all(&dir);
        assert!(file.binary);
        assert!(!file.truncated);
        assert!(file.content.is_empty());
        assert_eq!(file.size, 5_200_000);
    }

    #[test]
    fn detects_small_binary() {
        let dir = temp_dir("small-bin");
        fs::write(dir.join("data.bin"), [1u8, 2, 0, 4]).unwrap();
        let file = read_for_editor(&dir, "data.bin").unwrap();
        let _ = fs::remove_dir_all(&dir);
        assert!(file.binary);
        assert!(!file.truncated);
        assert!(file.content.is_empty());
    }

    #[test]
    fn refuses_to_delete_the_workspace_root() {
        let dir = temp_dir("keep-root");
        fs::write(dir.join("keep.txt"), "ok").unwrap();
        let err = delete_entry(&dir, "").unwrap_err();
        assert!(dir.join("keep.txt").exists());
        let _ = fs::remove_dir_all(&dir);
        assert!(err.to_string().contains("caminho") || err.to_string().contains("pasta"));
    }

    #[test]
    fn refuses_to_delete_git_metadata() {
        let dir = temp_dir("keep-git");
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join(".git").join("HEAD"), "ref: refs/heads/main\n").unwrap();
        let err = delete_entry(&dir, ".git").unwrap_err();
        assert!(dir.join(".git").join("HEAD").exists());
        let _ = fs::remove_dir_all(&dir);
        assert!(err.to_string().contains("git"));
    }

    #[test]
    fn maps_known_languages() {
        assert_eq!(language_for("train.py").as_deref(), Some("python"));
        assert_eq!(language_for("notes.MD").as_deref(), Some("markdown"));
        assert_eq!(language_for("model.bin"), None);
    }

    #[test]
    fn deletes_a_file_inside_the_workspace() {
        let dir = temp_dir("delete-file");
        fs::write(dir.join("gone.txt"), "bye").unwrap();
        delete_entry(&dir, "gone.txt").unwrap();
        assert!(!dir.join("gone.txt").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
