use std::fs;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::dataset::{self, Table};
use crate::error::{EngineError, Result};
use crate::paths::resolve_under;
use crate::store::Store;
use crate::venv::resolve_python;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinearModel {
    pub kind: String,
    pub features: Vec<String>,
    pub classes: Vec<String>,
    pub weights: Vec<Vec<f64>>,
    pub bias: Vec<f64>,
    pub means: Vec<f64>,
    pub stds: Vec<f64>,
}

pub fn begin_pipeline(store: &Store, pipeline_id: &str) -> Result<(String, Vec<Value>)> {
    let pipeline = store.get_pipeline(pipeline_id)?;
    let run = store.start_pipeline_run(pipeline_id)?;
    let steps = pipeline
        .definition
        .get("steps")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    Ok((run.id, steps))
}

pub fn execute_pipeline_steps(root: &Path, steps: &[Value]) -> (bool, String) {
    let mut log = String::new();
    let mut ok = true;
    for step in steps {
        let name = step.get("name").and_then(|v| v.as_str()).unwrap_or("step");
        let kind = step
            .get("kind")
            .and_then(|v| v.as_str())
            .unwrap_or("command");
        log.push_str(&format!("== {name} ({kind})\n"));
        let result = match kind {
            "train" | "command" => run_command_step(root, step),
            "profile" => run_profile_step(root, step),
            _ => Err(EngineError::msg(format!("passo desconhecido: {kind}"))),
        };
        match result {
            Ok(output) => log.push_str(&output),
            Err(err) => {
                ok = false;
                log.push_str(&format!("erro: {err}\n"));
                break;
            }
        }
        log.push('\n');
    }
    (ok, log)
}

pub fn run_pipeline(root: &Path, store: &Store, pipeline_id: &str) -> Result<String> {
    let (run_id, steps) = begin_pipeline(store, pipeline_id)?;
    let (ok, log) = execute_pipeline_steps(root, &steps);
    store.finish_pipeline_run(&run_id, if ok { "completed" } else { "failed" }, &log)?;
    Ok(log)
}

fn run_command_step(root: &Path, step: &Value) -> Result<String> {
    let command = step
        .get("command")
        .and_then(|v| v.as_str())
        .ok_or_else(|| EngineError::msg("passo sem command"))?;
    let python = resolve_python(root);
    let output = if command.ends_with(".py") {
        let script = resolve_under(root, command)?;
        Command::new(&python)
            .arg(script)
            .current_dir(root)
            .output()?
    } else {
        let mut parts = command.split_whitespace();
        let program = parts.next().unwrap_or("python");
        let args: Vec<_> = parts.collect();
        if program == "python" || program == "python3" {
            for arg in &args {
                if arg.ends_with(".py") {
                    resolve_under(root, arg)?;
                }
            }
            Command::new(&python)
                .args(args)
                .current_dir(root)
                .output()?
        } else {
            return Err(EngineError::msg(
                "pipelines executam scripts Python do projeto",
            ));
        }
    };
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    if !output.status.success() {
        return Err(EngineError::msg(text));
    }
    Ok(text)
}

fn run_profile_step(root: &Path, step: &Value) -> Result<String> {
    let dataset = step
        .get("dataset")
        .and_then(|v| v.as_str())
        .ok_or_else(|| EngineError::msg("passo profile sem dataset"))?;
    let profile = dataset::profile(root, dataset)?;
    Ok(serde_json::to_string_pretty(&profile)?)
}

pub fn load_linear_model(path: &Path) -> Result<LinearModel> {
    let raw = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

pub fn predict(model: &LinearModel, features: &Value) -> Result<Value> {
    let mut vector = Vec::new();
    for (idx, name) in model.features.iter().enumerate() {
        let raw = features
            .get(name)
            .and_then(|v| v.as_f64())
            .ok_or_else(|| EngineError::msg(format!("feature ausente: {name}")))?;
        let mean = model.means.get(idx).copied().unwrap_or(0.0);
        let std = model.stds.get(idx).copied().unwrap_or(1.0).max(1e-9);
        vector.push((raw - mean) / std);
    }
    let mut scores = Vec::new();
    for (class_idx, weights) in model.weights.iter().enumerate() {
        let mut score = model.bias.get(class_idx).copied().unwrap_or(0.0);
        for (w, x) in weights.iter().zip(vector.iter()) {
            score += w * x;
        }
        scores.push(score);
    }
    let probs = softmax(&scores);
    let (best_idx, best) = probs
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap_or((0, &0.0));
    Ok(json!({
        "label": model.classes.get(best_idx).cloned().unwrap_or_else(|| best_idx.to_string()),
        "confidence": best,
        "scores": model.classes.iter().zip(probs.iter()).map(|(c, p)| json!({"label": c, "probability": p})).collect::<Vec<_>>(),
    }))
}

fn softmax(scores: &[f64]) -> Vec<f64> {
    let max = scores.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let exps: Vec<f64> = scores.iter().map(|s| (s - max).exp()).collect();
    let sum: f64 = exps.iter().sum::<f64>().max(1e-12);
    exps.into_iter().map(|v| v / sum).collect()
}

pub fn check_drift(root: &Path, baseline: &str, current: &str) -> Result<Value> {
    let base = dataset::load_file(root, baseline, 50_000)?;
    let now = dataset::load_file(root, current, 50_000)?;
    let mut columns = Vec::new();
    let mut total = 0.0;
    let mut counted = 0.0;
    for name in &base.columns {
        if !now.columns.contains(name) {
            continue;
        }
        let left = numeric_column(&base, name);
        let right = numeric_column(&now, name);
        if left.len() < 5 || right.len() < 5 {
            continue;
        }
        let score = dataset::psi(&left, &right, 10);
        total += score;
        counted += 1.0;
        columns.push(json!({
            "column": name,
            "psi": score,
            "status": if score > 0.25 { "drift" } else if score > 0.1 { "watch" } else { "stable" }
        }));
    }
    let score = if counted == 0.0 { 0.0 } else { total / counted };
    Ok(json!({
        "score": score,
        "status": if score > 0.25 { "drift" } else if score > 0.1 { "watch" } else { "stable" },
        "columns": columns
    }))
}

fn numeric_column(table: &Table, name: &str) -> Vec<f64> {
    let Some(idx) = table.columns.iter().position(|c| c == name) else {
        return vec![];
    };
    table
        .rows
        .iter()
        .filter_map(|row| row.get(idx)?.as_deref()?.parse().ok())
        .collect()
}

pub fn export_model(root: &Path, artifact_path: &str, dest_rel: &str) -> Result<String> {
    let source = resolve_under(root, artifact_path)?;
    let dest = resolve_under(root, dest_rel)?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(&source, &dest)?;
    Ok(dest_rel.to_string())
}

pub fn due_pipelines(store: &Store) -> Result<Vec<String>> {
    let now = chrono::Utc::now();
    let mut due = Vec::new();
    for pipeline in store.list_pipelines()? {
        if !pipeline.enabled {
            continue;
        }
        let Some(schedule) = pipeline.schedule.as_deref() else {
            continue;
        };
        let minutes = parse_every_minutes(schedule);
        let Some(minutes) = minutes.filter(|value| *value > 0) else {
            continue;
        };
        let runs = store.list_pipeline_runs(Some(&pipeline.id))?;
        let should_run = match runs.first() {
            None => true,
            Some(last) => chrono::DateTime::parse_from_rfc3339(&last.started_at)
                .map(|started| now.signed_duration_since(started).num_minutes() >= minutes)
                .unwrap_or(true),
        };
        if should_run {
            due.push(pipeline.id);
        }
    }
    Ok(due)
}

fn parse_every_minutes(schedule: &str) -> Option<i64> {
    let trimmed = schedule.trim().to_ascii_lowercase();
    if let Some(rest) = trimmed.strip_prefix("every ") {
        if let Some(num) = rest.strip_suffix('m') {
            return num.trim().parse().ok();
        }
        if let Some(num) = rest.strip_suffix('h') {
            return num.trim().parse::<i64>().ok().map(|h| h * 60);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn parses_pipeline_schedules() {
        assert_eq!(parse_every_minutes("every 60m"), Some(60));
        assert_eq!(parse_every_minutes("every 2h"), Some(120));
        assert_eq!(parse_every_minutes("every 0m"), Some(0));
        assert_eq!(parse_every_minutes("every -5m"), Some(-5));
        assert_eq!(parse_every_minutes("daily"), None);
    }

    #[test]
    fn rejects_pipeline_scripts_outside_the_workspace() {
        let dir = std::env::temp_dir().join(format!(
            "stillk-runtime-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let err = run_command_step(&dir, &json!({"command": "../outside.py"})).unwrap_err();
        let _ = fs::remove_dir_all(&dir);
        assert!(err.to_string().contains("fora") || err.to_string().contains("workspace"));
    }

    #[test]
    fn export_stays_inside_the_workspace() {
        let dir = std::env::temp_dir().join(format!(
            "stillk-export-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("artifacts")).unwrap();
        fs::write(dir.join("artifacts").join("model.json"), "{}").unwrap();
        let exported = export_model(&dir, "artifacts/model.json", "artifacts/copy.json").unwrap();
        assert_eq!(exported, "artifacts/copy.json");
        assert!(dir.join("artifacts").join("copy.json").exists());
        let err = export_model(&dir, "../secret.json", "artifacts/copy.json").unwrap_err();
        let _ = fs::remove_dir_all(&dir);
        assert!(err.to_string().contains("fora") || err.to_string().contains("workspace"));
    }

    #[test]
    fn predicts_with_the_sample_model() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../samples/iris-classifier/artifacts/model.json");
        let model = load_linear_model(&path).unwrap();
        let prediction = predict(
            &model,
            &json!({
                "sepal_length": 5.1,
                "sepal_width": 3.5,
                "petal_length": 1.4,
                "petal_width": 0.2
            }),
        )
        .unwrap();
        assert_eq!(prediction["label"], "setosa");
        assert!(prediction["confidence"].as_f64().unwrap() > 0.5);
    }
}
