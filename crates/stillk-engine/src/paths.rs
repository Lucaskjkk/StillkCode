use std::path::{Component, Path, PathBuf};

use crate::error::{EngineError, Result};

/// Workspace paths are always relative to the open project.
/// A leading slash is stripped, so `/data/iris.csv` is treated as `data/iris.csv`.
/// Drive-letter and UNC paths stay absolute and are rejected.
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
        let trimmed = value
            .trim()
            .trim_start_matches("\\\\?\\")
            .replace('\\', "/");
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "stillk-paths-test-{}-{}-{name}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rejects_parent_and_absolute_paths() {
        assert!(normalize_rel("../secret").is_err());
        assert!(normalize_rel("foo/../../etc").is_err());
        if cfg!(windows) {
            assert!(normalize_rel("C:/Windows").is_err());
        }
        // Leading slashes are stripped, so a rooted-looking path stays inside the workspace.
        assert_eq!(
            normalize_rel("/data/iris.csv").unwrap(),
            PathBuf::from("data").join("iris.csv")
        );
        if cfg!(windows) {
            assert_eq!(
                normalize_rel("\\data\\iris.csv").unwrap(),
                PathBuf::from("data").join("iris.csv")
            );
        } else {
            // On Unix a backslash is a filename character, not a separator.
            assert_eq!(
                normalize_rel("\\data\\iris.csv").unwrap(),
                PathBuf::from("data\\iris.csv")
            );
        }
        assert!(normalize_rel("/../secret").is_err());
        assert!(normalize_rel("//etc/passwd").is_ok());
        assert_eq!(
            normalize_rel("//etc/passwd").unwrap(),
            PathBuf::from("etc").join("passwd")
        );
    }

    #[test]
    fn keeps_nested_relative_paths() {
        let clean = normalize_rel("data/iris.csv").unwrap();
        assert_eq!(clean, PathBuf::from("data").join("iris.csv"));
        assert!(normalize_rel("").unwrap().as_os_str().is_empty());
        assert!(normalize_rel("./notes.md").unwrap().ends_with("notes.md"));
    }

    #[test]
    fn resolve_under_stays_inside_root() {
        let dir = temp_dir("resolve");
        fs::write(dir.join("ok.txt"), "ok").unwrap();
        let resolved = resolve_under(&dir, "ok.txt").unwrap();
        assert!(resolved.ends_with("ok.txt"));
        let err = resolve_under(&dir, "../outside.txt").unwrap_err();
        let _ = fs::remove_dir_all(&dir);
        assert!(err.to_string().contains("fora") || err.to_string().contains("workspace"));
    }
}
