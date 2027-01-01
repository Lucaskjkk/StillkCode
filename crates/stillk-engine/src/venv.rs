use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::{EngineError, Result};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VenvInfo {
    pub path: String,
    pub python: String,
    pub exists: bool,
    pub packages: Vec<String>,
}

pub fn venv_dir(root: &Path) -> PathBuf {
    root.join(".venv")
}

pub fn python_bin(root: &Path) -> PathBuf {
    let dir = venv_dir(root);
    if cfg!(windows) {
        dir.join("Scripts").join("python.exe")
    } else {
        dir.join("bin").join("python")
    }
}

pub fn system_python() -> String {
    if cfg!(windows) {
        "python".into()
    } else {
        "python3".into()
    }
}

pub fn info(root: &Path) -> VenvInfo {
    let python = python_bin(root);
    let exists = python.exists();
    let packages = if exists {
        list_packages(&python).unwrap_or_default()
    } else {
        vec![]
    };
    VenvInfo {
        path: venv_dir(root).display().to_string(),
        python: if exists {
            python.display().to_string()
        } else {
            system_python()
        },
        exists,
        packages,
    }
}

pub fn create(root: &Path) -> Result<VenvInfo> {
    let dir = venv_dir(root);
    if !python_bin(root).exists() {
        let output = Command::new(system_python())
            .args(["-m", "venv", dir.to_str().unwrap_or(".venv")])
            .current_dir(root)
            .output()?;
        if !output.status.success() {
            return Err(EngineError::msg(format!(
                "falha ao criar venv: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }
    }
    Ok(info(root))
}

pub fn install(root: &Path, packages: &[String]) -> Result<VenvInfo> {
    if packages.is_empty() {
        return Err(EngineError::msg("informe ao menos um pacote"));
    }
    for package in packages {
        if !package
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.=<>[]".contains(c))
        {
            return Err(EngineError::msg(format!("pacote inválido: {package}")));
        }
    }
    create(root)?;
    let python = python_bin(root);
    let mut args = vec!["-m".into(), "pip".into(), "install".into()];
    args.extend(packages.iter().cloned());
    let output = Command::new(&python)
        .args(&args)
        .current_dir(root)
        .output()?;
    if !output.status.success() {
        return Err(EngineError::msg(format!(
            "pip falhou: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    Ok(info(root))
}

fn list_packages(python: &Path) -> Result<Vec<String>> {
    let output = Command::new(python)
        .args(["-m", "pip", "list", "--format=freeze"])
        .output()?;
    if !output.status.success() {
        return Ok(vec![]);
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect())
}

pub fn resolve_python(root: &Path) -> PathBuf {
    let venv = python_bin(root);
    if venv.exists() {
        venv
    } else {
        PathBuf::from(system_python())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_package_names() {
        let dir = std::env::temp_dir().join(format!(
            "stillk-venv-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let err = install(&dir, &["pandas; rm -rf /".into()]).unwrap_err();
        assert!(err.to_string().contains("inválido") || err.to_string().contains("pacote"));
    }

    #[test]
    fn python_bin_matches_the_platform() {
        let path = python_bin(Path::new("project"));
        if cfg!(windows) {
            assert!(path.ends_with("Scripts/python.exe") || path.ends_with("Scripts\\python.exe"));
        } else {
            assert!(path.ends_with("bin/python"));
        }
    }
}
