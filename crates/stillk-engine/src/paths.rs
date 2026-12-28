use std::path::{Component, Path, PathBuf};

use crate::error::{EngineError, Result};

pub fn normalize_rel(rel: &str) -> Result<PathBuf> {
    let trimmed = rel.trim().trim_start_matches(['/', '\\']);
    if trimmed.is_empty() {
        return Ok(PathBuf::new());
    }
    let path = PathBuf::from(trimmed);
    if path.is_absolute() {
        return Err(EngineError::msg("caminho absoluto não é permitido"));
    }
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(EngineError::msg("caminho fora do workspace"));
            }
            _ => return Err(EngineError::msg("caminho inválido")),
        }
    }
    Ok(clean)
}

pub fn resolve_under(root: &Path, rel: &str) -> Result<PathBuf> {
    let clean = normalize_rel(rel)?;
    let joined = if clean.as_os_str().is_empty() {
        root.to_path_buf()
    } else {
        root.join(clean)
    };
    let root_canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    if joined.exists() {
        let canon = joined.canonicalize()?;
        if !canon.starts_with(&root_canon) {
            return Err(EngineError::msg("caminho fora do workspace"));
        }
        return Ok(canon);
    }
    if let Some(parent) = joined.parent() {
        if parent.exists() {
            let parent_canon = parent.canonicalize()?;
            if !parent_canon.starts_with(&root_canon) {
                return Err(EngineError::msg("caminho fora do workspace"));
            }
        }
    }
    Ok(joined)
}

pub fn display_path(path: &Path) -> String {
    let canon = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let text = canon.to_string_lossy();
    text.strip_prefix("\\\\?\\")
        .unwrap_or(text.as_ref())
        .replace('\\', "/")
}

pub fn same_path(left: &str, right: &str) -> bool {
    let normalize = |value: &str| {
        let trimmed = value.trim().trim_start_matches("\\\\?\\").replace('\\', "/");
        let trimmed = trimmed.trim_end_matches('/').to_string();
        if cfg!(windows) {
            trimmed.to_ascii_lowercase()
        } else {
            trimmed
        }
    };
    let left = Path::new(left);
    let right = Path::new(right);
    if left.exists() && right.exists() {
        return normalize(&display_path(left)) == normalize(&display_path(right));
    }
    normalize(&left.to_string_lossy()) == normalize(&right.to_string_lossy())
}

pub fn rel_from_root(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}
