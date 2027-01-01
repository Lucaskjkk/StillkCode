use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{EngineError, Result};
use crate::files;
use crate::paths::resolve_under;
use crate::venv::resolve_python;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notebook {
    pub path: String,
    pub cells: Vec<NotebookCell>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotebookCell {
    pub index: usize,
    pub cell_type: String,
    pub source: String,
    pub outputs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CellResult {
    pub index: usize,
    pub stdout: String,
    pub stderr: String,
    pub ok: bool,
}

pub fn list(root: &Path) -> Result<Vec<String>> {
    files::list_by_ext(root, &["ipynb"])
}

pub fn load(root: &Path, rel: &str) -> Result<Notebook> {
    let raw = files::read_text(root, rel)?;
    let value: Value = serde_json::from_str(&raw)?;
    let cells = value
        .get("cells")
        .and_then(|c| c.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(index, cell)| {
            let source = join_source(cell.get("source"));
            let outputs = cell
                .get("outputs")
                .and_then(|o| o.as_array())
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| {
                            item.get("text").map(join_source_value).or_else(|| {
                                item.get("data")?.get("text/plain").map(join_source_value)
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            NotebookCell {
                index,
                cell_type: cell
                    .get("cell_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("code")
                    .to_string(),
                source,
                outputs,
            }
        })
        .collect();
    Ok(Notebook {
        path: rel.to_string(),
        cells,
    })
}

pub fn run_cell(root: &Path, rel: &str, index: usize) -> Result<CellResult> {
    let notebook = load(root, rel)?;
    let cell = notebook
        .cells
        .get(index)
        .ok_or_else(|| EngineError::msg("célula inexistente"))?;
    if cell.cell_type != "code" {
        return Ok(CellResult {
            index,
            stdout: cell.source.clone(),
            stderr: String::new(),
            ok: true,
        });
    }
    let python = resolve_python(root);
    let prelude = notebook
        .cells
        .iter()
        .take(index)
        .filter(|c| c.cell_type == "code")
        .map(|c| c.source.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let script = format!("{prelude}\n{}\n", cell.source);
    let script_path = std::env::temp_dir().join(format!(
        "stillk-notebook-{}-{}.py",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    std::fs::write(&script_path, script)?;
    let output = Command::new(python)
        .arg(&script_path)
        .current_dir(root)
        .output();
    let _ = std::fs::remove_file(&script_path);
    let output = output?;
    let result = CellResult {
        index,
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        ok: output.status.success(),
    };
    persist_output(root, rel, index, &result)?;
    Ok(result)
}

pub fn run_all(root: &Path, rel: &str) -> Result<Vec<CellResult>> {
    let notebook = load(root, rel)?;
    let mut results = Vec::new();
    for cell in notebook.cells {
        if cell.cell_type == "code" {
            results.push(run_cell(root, rel, cell.index)?);
        }
    }
    Ok(results)
}

fn persist_output(root: &Path, rel: &str, index: usize, result: &CellResult) -> Result<()> {
    let path = resolve_under(root, rel)?;
    let raw = std::fs::read_to_string(&path)?;
    let mut value: Value = serde_json::from_str(&raw)?;
    if let Some(cells) = value.get_mut("cells").and_then(|c| c.as_array_mut()) {
        if let Some(cell) = cells.get_mut(index) {
            let text = if result.ok {
                result.stdout.clone()
            } else {
                format!("{}{}", result.stdout, result.stderr)
            };
            cell["outputs"] = json!([{
                "output_type": "stream",
                "name": if result.ok { "stdout" } else { "stderr" },
                "text": text
            }]);
            let next_count = cell
                .get("execution_count")
                .and_then(|value| value.as_i64())
                .unwrap_or(0)
                + 1;
            cell["execution_count"] = json!(next_count);
        }
    }
    std::fs::write(path, serde_json::to_string_pretty(&value)?)?;
    Ok(())
}

fn join_source(value: Option<&Value>) -> String {
    value.map(join_source_value).unwrap_or_default()
}

fn join_source_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|item| item.as_str())
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples/iris-classifier")
    }

    fn copy_sample_workspace(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "stillk-notebook-test-{}-{}-{name}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        std::fs::create_dir_all(dir.join("notebooks")).unwrap();
        let root = sample_root();
        std::fs::copy(
            root.join("data").join("iris.csv"),
            dir.join("data").join("iris.csv"),
        )
        .unwrap();
        std::fs::copy(
            root.join("notebooks").join("explore.ipynb"),
            dir.join("notebooks").join("explore.ipynb"),
        )
        .unwrap();
        dir
    }

    #[test]
    fn loads_the_sample_notebook() {
        let notebook = load(&sample_root(), "notebooks/explore.ipynb").unwrap();
        assert_eq!(notebook.cells.len(), 2);
        assert_eq!(notebook.cells[0].cell_type, "markdown");
        assert!(notebook.cells[1].source.contains("iris.csv"));
        assert!(notebook.cells[1]
            .outputs
            .iter()
            .any(|line| line.contains("150")));
    }

    #[test]
    fn runs_the_sample_notebook_cell() {
        let dir = copy_sample_workspace("run-cell");
        let result = run_cell(&dir, "notebooks/explore.ipynb", 1).unwrap();
        let notebook = load(&dir, "notebooks/explore.ipynb").unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(result.ok, "stderr: {}", result.stderr);
        assert!(result.stdout.contains("linhas 150"));
        assert!(result.stdout.contains("petal_width"));
        assert!(notebook.cells[1]
            .outputs
            .iter()
            .any(|line| line.contains("150")));
    }

    #[test]
    fn markdown_cells_return_their_source() {
        let dir = copy_sample_workspace("markdown");
        let result = run_cell(&dir, "notebooks/explore.ipynb", 0).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(result.ok);
        assert!(result.stdout.contains("Exploração do iris"));
    }

    #[test]
    fn persist_keeps_notebook_metadata() {
        let dir = copy_sample_workspace("metadata");
        let path = dir.join("notebooks").join("explore.ipynb");
        let mut value: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        value["metadata"]["stillk_keep"] = json!("yes");
        value["cells"][0]["metadata"]["keep_cell"] = json!(true);
        std::fs::write(&path, serde_json::to_string_pretty(&value).unwrap()).unwrap();
        let before_count = value["cells"][1]["execution_count"].as_i64().unwrap_or(0);

        let result = run_cell(&dir, "notebooks/explore.ipynb", 1).unwrap();
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let _ = std::fs::remove_dir_all(&dir);

        assert!(result.ok, "stderr: {}", result.stderr);
        assert_eq!(saved["nbformat"], 4);
        assert_eq!(saved["nbformat_minor"], 5);
        assert_eq!(saved["metadata"]["kernelspec"]["name"], "python3");
        assert_eq!(saved["metadata"]["stillk_keep"], "yes");
        assert_eq!(saved["cells"][0]["metadata"]["keep_cell"], true);
        assert_eq!(saved["cells"][0]["cell_type"], "markdown");
        assert_eq!(
            saved["cells"][1]["execution_count"].as_i64().unwrap(),
            before_count + 1
        );
        let keys: Vec<&str> = saved
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            vec!["cells", "metadata", "nbformat", "nbformat_minor"]
        );
    }
}
