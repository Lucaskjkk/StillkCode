use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{EngineError, Result};
use crate::git;
use crate::store::{Project, Store};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateProject {
    pub name: String,
    pub language: String,
    pub template: String,
}

pub fn projects_root(data_dir: &Path) -> PathBuf {
    data_dir.join("projects")
}

pub fn create(data_dir: &Path, store: &Store, input: &CreateProject) -> Result<Project> {
    let slug = slugify(&input.name);
    if slug.is_empty() {
        return Err(EngineError::msg("nome de projeto inválido"));
    }
    let path = projects_root(data_dir).join(&slug);
    if path.exists() {
        return Err(EngineError::msg("já existe um projeto com esse nome"));
    }
    fs::create_dir_all(path.join("data"))?;
    fs::create_dir_all(path.join("notebooks"))?;
    fs::create_dir_all(path.join("artifacts"))?;
    write_template(&path, &input.language, &input.template)?;
    git::init_if_needed(&path)?;
    store.upsert_project(&input.name, &path.display().to_string(), &input.language)
}

pub fn open_existing(store: &Store, path: &Path) -> Result<Project> {
    if !path.exists() {
        return Err(EngineError::msg("pasta do projeto não existe"));
    }
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let path = path.as_path();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "projeto".into());
    let language = detect_language(path);
    store.upsert_project(&name, &path.display().to_string(), &language)
}

fn write_template(path: &Path, language: &str, template: &str) -> Result<()> {
    let readme = format!(
        "# {}\n\nProjeto {} criado no StillkCode.\n",
        path.file_name().unwrap().to_string_lossy(),
        language
    );
    fs::write(path.join("README.md"), readme)?;
    match language {
        "r" => fs::write(path.join("train.R"), "print('treino em R')\n")?,
        "julia" => fs::write(path.join("train.jl"), "println(\"treino em Julia\")\n")?,
        _ => {
            fs::write(path.join("train.py"), "print('treino inicial')\n")?;
            if template == "classification" {
                fs::write(
                    path.join("notebooks").join("explore.ipynb"),
                    sample_notebook(),
                )?;
            }
        }
    }
    Ok(())
}

fn sample_notebook() -> &'static str {
    r##"{
  "cells": [
    {
      "cell_type": "markdown",
      "metadata": {},
      "source": ["# Exploracao\n", "Rode a proxima celula para inspecionar o dataset."]
    },
    {
      "cell_type": "code",
      "metadata": {},
      "outputs": [],
      "source": ["print('notebook pronto')\n"]
    }
  ],
  "metadata": {},
  "nbformat": 4,
  "nbformat_minor": 5
}
"##
}

fn detect_language(path: &Path) -> String {
    if path.join("train.R").exists() {
        "r".into()
    } else if path.join("train.jl").exists() {
        "julia".into()
    } else {
        "python".into()
    }
}

fn slugify(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_normalizes_project_names() {
        assert_eq!(slugify("Iris Classifier"), "iris-classifier");
        assert_eq!(slugify("  Modelo 2  "), "modelo-2");
        assert_eq!(slugify("***"), "");
    }

    #[test]
    fn detect_language_from_train_files() {
        let dir = std::env::temp_dir().join(format!(
            "stillk-lang-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("train.R"), "print(1)\n").unwrap();
        assert_eq!(detect_language(&dir), "r");
        let _ = fs::remove_dir_all(&dir);
    }
}
