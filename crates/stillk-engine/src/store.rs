use std::path::Path;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::{EngineError, Result};

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS projects (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  path TEXT NOT NULL UNIQUE,
  language TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS experiments (
  id TEXT PRIMARY KEY,
  project_id TEXT,
  name TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS runs (
  id TEXT PRIMARY KEY,
  experiment_id TEXT NOT NULL,
  name TEXT NOT NULL,
  status TEXT NOT NULL,
  started_at TEXT NOT NULL,
  finished_at TEXT,
  notes TEXT
);

CREATE TABLE IF NOT EXISTS params (
  run_id TEXT NOT NULL,
  key TEXT NOT NULL,
  value TEXT NOT NULL,
  PRIMARY KEY (run_id, key)
);

CREATE TABLE IF NOT EXISTS metrics (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  run_id TEXT NOT NULL,
  key TEXT NOT NULL,
  value REAL NOT NULL,
  step INTEGER NOT NULL,
  logged_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS artifacts (
  id TEXT PRIMARY KEY,
  run_id TEXT NOT NULL,
  name TEXT NOT NULL,
  path TEXT NOT NULL,
  kind TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS models (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  task TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS model_versions (
  id TEXT PRIMARY KEY,
  model_id TEXT NOT NULL,
  version INTEGER NOT NULL,
  run_id TEXT,
  stage TEXT NOT NULL,
  metrics_json TEXT NOT NULL,
  artifact_path TEXT NOT NULL,
  notes TEXT,
  created_at TEXT NOT NULL,
  UNIQUE (model_id, version)
);

CREATE TABLE IF NOT EXISTS model_events (
  id TEXT PRIMARY KEY,
  model_id TEXT NOT NULL,
  version INTEGER,
  action TEXT NOT NULL,
  detail TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS pipelines (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  definition_json TEXT NOT NULL,
  schedule TEXT,
  enabled INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS pipeline_runs (
  id TEXT PRIMARY KEY,
  pipeline_id TEXT NOT NULL,
  status TEXT NOT NULL,
  log TEXT NOT NULL,
  started_at TEXT NOT NULL,
  finished_at TEXT
);

CREATE TABLE IF NOT EXISTS deployments (
  id TEXT PRIMARY KEY,
  model_id TEXT NOT NULL,
  version INTEGER NOT NULL,
  name TEXT NOT NULL,
  status TEXT NOT NULL,
  endpoint TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS drift_reports (
  id TEXT PRIMARY KEY,
  deployment_id TEXT NOT NULL,
  score REAL NOT NULL,
  detail_json TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sql_connections (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  engine TEXT NOT NULL,
  url TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS chats (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  mode TEXT NOT NULL,
  model TEXT NOT NULL,
  project_path TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS chat_messages (
  id TEXT PRIMARY KEY,
  chat_id TEXT NOT NULL,
  role TEXT NOT NULL,
  text TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS channels (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  name TEXT NOT NULL,
  status TEXT NOT NULL,
  detail TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS agents (
  id TEXT PRIMARY KEY,
  project_path TEXT NOT NULL,
  title TEXT NOT NULL,
  task TEXT NOT NULL,
  provider TEXT NOT NULL,
  status TEXT NOT NULL,
  result TEXT NOT NULL,
  files TEXT NOT NULL,
  error TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS providers (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  name TEXT NOT NULL UNIQUE,
  base_url TEXT NOT NULL,
  api_key TEXT NOT NULL,
  model TEXT NOT NULL,
  protocol TEXT NOT NULL,
  active INTEGER NOT NULL DEFAULT 0,
  enabled INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS repo_hosts (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  name TEXT NOT NULL,
  base_url TEXT NOT NULL,
  token TEXT NOT NULL,
  account TEXT NOT NULL,
  created_at TEXT NOT NULL,
  refresh_token TEXT NOT NULL DEFAULT '',
  token_expires_at INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS repo_oauth_apps (
  kind TEXT PRIMARY KEY,
  client_id TEXT NOT NULL,
  client_secret TEXT NOT NULL,
  slug TEXT NOT NULL,
  callback_base TEXT NOT NULL
);
"#;

pub struct Store {
    conn: Connection,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub language: String,
    pub created_at: String,
    pub last_opened_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chat {
    pub id: String,
    pub title: String,
    pub mode: String,
    pub model: String,
    pub project_path: Option<String>,
    pub branch: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    pub chat_id: String,
    pub role: String,
    pub text: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentRun {
    pub id: String,
    pub project_path: String,
    pub title: String,
    pub task: String,
    pub provider: String,
    pub status: String,
    pub result: String,
    pub files: Vec<String>,
    pub error: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub status: String,
    pub detail: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Provider {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub base_url: String,
    pub model: String,
    pub protocol: String,
    pub has_key: bool,
    pub active: bool,
    pub enabled: bool,
    pub created_at: String,
}

pub type ProviderUsageRow = (Provider, i64, Option<i64>, Option<i64>);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoHost {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub base_url: String,
    pub account: String,
    pub has_token: bool,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct RepoHostAuth {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub base_url: String,
    pub token: String,
    pub account: String,
    pub refresh_token: String,
    pub token_expires_at: i64,
}

#[derive(Debug, Clone)]
pub struct RepoOAuthApp {
    pub kind: String,
    pub client_id: String,
    pub client_secret: String,
    pub slug: String,
    pub callback_base: String,
}

#[derive(Debug, Clone)]
pub struct ProviderAuth {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub protocol: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Experiment {
    pub id: String,
    pub project_id: Option<String>,
    pub name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Run {
    pub id: String,
    pub experiment_id: String,
    pub name: String,
    pub status: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub notes: Option<String>,
    pub params: Value,
    pub metrics: Vec<MetricPoint>,
    pub artifacts: Vec<Artifact>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricPoint {
    pub key: String,
    pub value: f64,
    pub step: i64,
    pub logged_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Artifact {
    pub id: String,
    pub run_id: String,
    pub name: String,
    pub path: String,
    pub kind: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRecord {
    pub id: String,
    pub name: String,
    pub task: String,
    pub created_at: String,
    pub versions: Vec<ModelVersion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelVersion {
    pub id: String,
    pub model_id: String,
    pub version: i64,
    pub run_id: Option<String>,
    pub stage: String,
    pub metrics: Value,
    pub artifact_path: String,
    pub notes: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelEvent {
    pub id: String,
    pub model_id: String,
    pub version: Option<i64>,
    pub action: String,
    pub detail: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pipeline {
    pub id: String,
    pub name: String,
    pub definition: Value,
    pub schedule: Option<String>,
    pub enabled: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineRun {
    pub id: String,
    pub pipeline_id: String,
    pub status: String,
    pub log: String,
    pub started_at: String,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Deployment {
    pub id: String,
    pub model_id: String,
    pub version: i64,
    pub name: String,
    pub status: String,
    pub endpoint: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriftReport {
    pub id: String,
    pub deployment_id: String,
    pub score: f64,
    pub detail: Value,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SqlConnection {
    pub id: String,
    pub name: String,
    pub engine: String,
    pub url: String,
    pub created_at: String,
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        let _ = conn.execute(
            "ALTER TABLE providers ADD COLUMN enabled INTEGER NOT NULL DEFAULT 1",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE providers ADD COLUMN tokens_used INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = conn.execute("ALTER TABLE providers ADD COLUMN usage_limit INTEGER", []);
        let _ = conn.execute(
            "ALTER TABLE providers ADD COLUMN usage_remaining INTEGER",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE repo_hosts ADD COLUMN refresh_token TEXT NOT NULL DEFAULT ''",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE repo_hosts ADD COLUMN token_expires_at INTEGER NOT NULL DEFAULT 0",
            [],
        );
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS repo_oauth_apps (
              kind TEXT PRIMARY KEY,
              client_id TEXT NOT NULL,
              client_secret TEXT NOT NULL,
              slug TEXT NOT NULL,
              callback_base TEXT NOT NULL
            );",
        )?;
        let _ = conn.execute("ALTER TABLE chats ADD COLUMN branch TEXT", []);
        let _ = conn.execute("ALTER TABLE projects ADD COLUMN last_opened_at TEXT", []);
        let store = Self { conn };
        store.normalize_project_paths()?;
        Ok(store)
    }

    fn normalize_project_paths(&self) -> Result<()> {
        let projects = self.list_projects_raw()?;
        let mut kept: Vec<(String, String, String)> = Vec::new();
        for project in projects {
            let normalized = crate::paths::display_path(Path::new(&project.path));
            if kept
                .iter()
                .any(|(path, _, _)| crate::paths::same_path(path, &normalized))
            {
                let _ = self.conn.execute(
                    "UPDATE chats SET project_path = ?1 WHERE project_path = ?2",
                    params![normalized, project.path],
                );
                let _ = self
                    .conn
                    .execute("DELETE FROM projects WHERE id = ?1", params![project.id]);
                continue;
            }
            kept.push((normalized, project.id, project.path));
        }
        for (normalized, id, previous) in kept {
            if previous != normalized {
                let _ = self.conn.execute(
                    "UPDATE projects SET path = ?1 WHERE id = ?2",
                    params![normalized, id],
                );
                let _ = self.conn.execute(
                    "UPDATE chats SET project_path = ?1 WHERE project_path = ?2",
                    params![normalized, previous],
                );
            }
        }
        Ok(())
    }

    fn list_projects_raw(&self) -> Result<Vec<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, path, language, created_at, last_opened_at FROM projects ORDER BY COALESCE(last_opened_at, created_at) DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Project {
                id: row.get(0)?,
                name: row.get(1)?,
                path: row.get(2)?,
                language: row.get(3)?,
                created_at: row.get(4)?,
                last_opened_at: row.get(5)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn list_projects(&self) -> Result<Vec<Project>> {
        self.normalize_project_paths()?;
        self.list_projects_raw()
    }

    pub fn upsert_project(&self, name: &str, path: &str, language: &str) -> Result<Project> {
        let path = crate::paths::display_path(Path::new(path));
        let path = path.as_str();
        if let Some(existing) = self.project_by_path(path)? {
            let stamp = now();
            self.conn.execute(
                "UPDATE projects SET last_opened_at = ?1 WHERE id = ?2",
                params![stamp, existing.id],
            )?;
            return Ok(Project {
                last_opened_at: Some(stamp),
                ..existing
            });
        }
        let project = Project {
            id: new_id(),
            name: name.to_string(),
            path: path.to_string(),
            language: language.to_string(),
            created_at: now(),
            last_opened_at: Some(now()),
        };
        self.conn.execute(
            "INSERT INTO projects (id, name, path, language, created_at, last_opened_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                project.id,
                project.name,
                project.path,
                project.language,
                project.created_at,
                project.last_opened_at
            ],
        )?;
        Ok(project)
    }

    pub fn project_by_path(&self, path: &str) -> Result<Option<Project>> {
        self.conn
            .query_row(
                "SELECT id, name, path, language, created_at, last_opened_at FROM projects WHERE path = ?1",
                params![path],
                |row| {
                    Ok(Project {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        path: row.get(2)?,
                        language: row.get(3)?,
                        created_at: row.get(4)?,
                        last_opened_at: row.get(5)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn list_experiments(&self) -> Result<Vec<Experiment>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, project_id, name, created_at FROM experiments ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Experiment {
                id: row.get(0)?,
                project_id: row.get(1)?,
                name: row.get(2)?,
                created_at: row.get(3)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn create_experiment(&self, name: &str, project_id: Option<&str>) -> Result<Experiment> {
        let experiment = Experiment {
            id: new_id(),
            project_id: project_id.map(|s| s.to_string()),
            name: name.to_string(),
            created_at: now(),
        };
        self.conn.execute(
            "INSERT INTO experiments (id, project_id, name, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![
                experiment.id,
                experiment.project_id,
                experiment.name,
                experiment.created_at
            ],
        )?;
        Ok(experiment)
    }

    fn require_experiment(&self, experiment_id: &str) -> Result<()> {
        let found: Option<i64> = self
            .conn
            .query_row(
                "SELECT 1 FROM experiments WHERE id = ?1",
                params![experiment_id],
                |_| Ok(1),
            )
            .optional()?;
        if found.is_none() {
            return Err(EngineError::msg("experimento não encontrado"));
        }
        Ok(())
    }

    fn require_run(&self, run_id: &str) -> Result<()> {
        let found: Option<i64> = self
            .conn
            .query_row("SELECT 1 FROM runs WHERE id = ?1", params![run_id], |_| {
                Ok(1)
            })
            .optional()?;
        if found.is_none() {
            return Err(EngineError::msg("run não encontrado"));
        }
        Ok(())
    }

    pub fn start_run(&self, experiment_id: &str, name: &str) -> Result<Run> {
        self.require_experiment(experiment_id)?;
        let run = Run {
            id: new_id(),
            experiment_id: experiment_id.to_string(),
            name: name.to_string(),
            status: "running".into(),
            started_at: now(),
            finished_at: None,
            notes: None,
            params: json!({}),
            metrics: vec![],
            artifacts: vec![],
        };
        self.conn.execute(
            "INSERT INTO runs (id, experiment_id, name, status, started_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![run.id, run.experiment_id, run.name, run.status, run.started_at],
        )?;
        Ok(run)
    }

    pub fn log_param(&self, run_id: &str, key: &str, value: &str) -> Result<()> {
        self.require_run(run_id)?;
        self.conn.execute(
            "INSERT INTO params (run_id, key, value) VALUES (?1, ?2, ?3)
             ON CONFLICT(run_id, key) DO UPDATE SET value = excluded.value",
            params![run_id, key, value],
        )?;
        Ok(())
    }

    pub fn log_metric(&self, run_id: &str, key: &str, value: f64, step: i64) -> Result<()> {
        self.require_run(run_id)?;
        self.conn.execute(
            "INSERT INTO metrics (run_id, key, value, step, logged_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![run_id, key, value, step, now()],
        )?;
        Ok(())
    }

    pub fn log_artifact(
        &self,
        run_id: &str,
        name: &str,
        path: &str,
        kind: &str,
    ) -> Result<Artifact> {
        self.require_run(run_id)?;
        let artifact = Artifact {
            id: new_id(),
            run_id: run_id.to_string(),
            name: name.to_string(),
            path: path.to_string(),
            kind: kind.to_string(),
            created_at: now(),
        };
        self.conn.execute(
            "INSERT INTO artifacts (id, run_id, name, path, kind, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                artifact.id,
                artifact.run_id,
                artifact.name,
                artifact.path,
                artifact.kind,
                artifact.created_at
            ],
        )?;
        Ok(artifact)
    }

    pub fn finish_run(&self, run_id: &str, status: &str, notes: Option<&str>) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE runs SET status = ?1, finished_at = ?2, notes = ?3 WHERE id = ?4",
            params![status, now(), notes, run_id],
        )?;
        if changed == 0 {
            return Err(EngineError::msg("run não encontrado"));
        }
        Ok(())
    }

    pub fn get_run(&self, run_id: &str) -> Result<Run> {
        let mut run = self
            .conn
            .query_row(
                "SELECT id, experiment_id, name, status, started_at, finished_at, notes FROM runs WHERE id = ?1",
                params![run_id],
                |row| {
                    Ok(Run {
                        id: row.get(0)?,
                        experiment_id: row.get(1)?,
                        name: row.get(2)?,
                        status: row.get(3)?,
                        started_at: row.get(4)?,
                        finished_at: row.get(5)?,
                        notes: row.get(6)?,
                        params: json!({}),
                        metrics: vec![],
                        artifacts: vec![],
                    })
                },
            )
            .optional()?
            .ok_or_else(|| EngineError::msg("run não encontrado"))?;
        run.params = self.run_params(run_id)?;
        run.metrics = self.run_metrics(run_id)?;
        run.artifacts = self.run_artifacts(run_id)?;
        Ok(run)
    }

    pub fn list_runs(&self, experiment_id: Option<&str>) -> Result<Vec<Run>> {
        let mut ids = Vec::new();
        if let Some(experiment_id) = experiment_id {
            let mut stmt = self
                .conn
                .prepare("SELECT id FROM runs WHERE experiment_id = ?1 ORDER BY started_at DESC")?;
            let rows = stmt.query_map(params![experiment_id], |row| row.get::<_, String>(0))?;
            ids.extend(rows.filter_map(|r| r.ok()));
        } else {
            let mut stmt = self
                .conn
                .prepare("SELECT id FROM runs ORDER BY started_at DESC")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            ids.extend(rows.filter_map(|r| r.ok()));
        }
        ids.into_iter().map(|id| self.get_run(&id)).collect()
    }

    fn run_params(&self, run_id: &str) -> Result<Value> {
        let mut stmt = self
            .conn
            .prepare("SELECT key, value FROM params WHERE run_id = ?1")?;
        let rows = stmt.query_map(params![run_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut map = serde_json::Map::new();
        for row in rows.flatten() {
            map.insert(row.0, Value::String(row.1));
        }
        Ok(Value::Object(map))
    }

    fn run_metrics(&self, run_id: &str) -> Result<Vec<MetricPoint>> {
        let mut stmt = self.conn.prepare(
            "SELECT key, value, step, logged_at FROM metrics WHERE run_id = ?1 ORDER BY step, id",
        )?;
        let rows = stmt.query_map(params![run_id], |row| {
            Ok(MetricPoint {
                key: row.get(0)?,
                value: row.get(1)?,
                step: row.get(2)?,
                logged_at: row.get(3)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    fn run_artifacts(&self, run_id: &str) -> Result<Vec<Artifact>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, run_id, name, path, kind, created_at FROM artifacts WHERE run_id = ?1",
        )?;
        let rows = stmt.query_map(params![run_id], |row| {
            Ok(Artifact {
                id: row.get(0)?,
                run_id: row.get(1)?,
                name: row.get(2)?,
                path: row.get(3)?,
                kind: row.get(4)?,
                created_at: row.get(5)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn list_models(&self) -> Result<Vec<ModelRecord>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, task, created_at FROM models ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |row| {
            Ok(ModelRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                task: row.get(2)?,
                created_at: row.get(3)?,
                versions: vec![],
            })
        })?;
        let mut models: Vec<ModelRecord> = rows.filter_map(|r| r.ok()).collect();
        for model in &mut models {
            model.versions = self.list_versions(&model.id)?;
        }
        Ok(models)
    }

    pub fn create_model(&self, name: &str, task: &str) -> Result<ModelRecord> {
        if let Some(existing) = self.model_by_name(name)? {
            return Ok(existing);
        }
        let model = ModelRecord {
            id: new_id(),
            name: name.to_string(),
            task: task.to_string(),
            created_at: now(),
            versions: vec![],
        };
        self.conn.execute(
            "INSERT INTO models (id, name, task, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![model.id, model.name, model.task, model.created_at],
        )?;
        self.add_model_event(&model.id, None, "create", "modelo registrado")?;
        Ok(model)
    }

    pub fn model_by_name(&self, name: &str) -> Result<Option<ModelRecord>> {
        let model = self
            .conn
            .query_row(
                "SELECT id, name, task, created_at FROM models WHERE name = ?1",
                params![name],
                |row| {
                    Ok(ModelRecord {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        task: row.get(2)?,
                        created_at: row.get(3)?,
                        versions: vec![],
                    })
                },
            )
            .optional()?;
        if let Some(mut model) = model {
            model.versions = self.list_versions(&model.id)?;
            Ok(Some(model))
        } else {
            Ok(None)
        }
    }

    pub fn get_model(&self, model_id: &str) -> Result<ModelRecord> {
        let mut model = self
            .conn
            .query_row(
                "SELECT id, name, task, created_at FROM models WHERE id = ?1",
                params![model_id],
                |row| {
                    Ok(ModelRecord {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        task: row.get(2)?,
                        created_at: row.get(3)?,
                        versions: vec![],
                    })
                },
            )
            .optional()?
            .ok_or_else(|| EngineError::msg("modelo não encontrado"))?;
        model.versions = self.list_versions(model_id)?;
        Ok(model)
    }

    pub fn register_version(
        &self,
        model_id: &str,
        run_id: Option<&str>,
        metrics: &Value,
        artifact_path: &str,
        notes: Option<&str>,
    ) -> Result<ModelVersion> {
        self.get_model(model_id)?;
        if let Some(run_id) = run_id {
            self.require_run(run_id)?;
        }
        let next: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(version), 0) + 1 FROM model_versions WHERE model_id = ?1",
            params![model_id],
            |row| row.get(0),
        )?;
        let version = ModelVersion {
            id: new_id(),
            model_id: model_id.to_string(),
            version: next,
            run_id: run_id.map(|s| s.to_string()),
            stage: "staging".into(),
            metrics: metrics.clone(),
            artifact_path: artifact_path.to_string(),
            notes: notes.map(|s| s.to_string()),
            created_at: now(),
        };
        self.conn.execute(
            "INSERT INTO model_versions (id, model_id, version, run_id, stage, metrics_json, artifact_path, notes, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                version.id,
                version.model_id,
                version.version,
                version.run_id,
                version.stage,
                version.metrics.to_string(),
                version.artifact_path,
                version.notes,
                version.created_at
            ],
        )?;
        self.add_model_event(
            model_id,
            Some(next),
            "register",
            &format!("version {next} registered"),
        )?;
        Ok(version)
    }

    pub fn set_stage(&self, model_id: &str, version: i64, stage: &str) -> Result<()> {
        if !matches!(stage, "staging" | "production" | "archived") {
            return Err(EngineError::msg("estágio inválido"));
        }
        self.get_model(model_id)?;
        let changed = self.conn.execute(
            "UPDATE model_versions SET stage = ?1 WHERE model_id = ?2 AND version = ?3",
            params![stage, model_id, version],
        )?;
        if changed == 0 {
            return Err(EngineError::msg("versão não encontrada"));
        }
        self.add_model_event(
            model_id,
            Some(version),
            "stage",
            &format!("version {version} moved to {stage}"),
        )?;
        Ok(())
    }

    pub fn list_versions(&self, model_id: &str) -> Result<Vec<ModelVersion>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, model_id, version, run_id, stage, metrics_json, artifact_path, notes, created_at
             FROM model_versions WHERE model_id = ?1 ORDER BY version DESC",
        )?;
        let rows = stmt.query_map(params![model_id], |row| {
            let metrics_raw: String = row.get(5)?;
            Ok(ModelVersion {
                id: row.get(0)?,
                model_id: row.get(1)?,
                version: row.get(2)?,
                run_id: row.get(3)?,
                stage: row.get(4)?,
                metrics: serde_json::from_str(&metrics_raw).unwrap_or(json!({})),
                artifact_path: row.get(6)?,
                notes: row.get(7)?,
                created_at: row.get(8)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn model_history(&self, model_id: &str) -> Result<Vec<ModelEvent>> {
        self.get_model(model_id)?;
        let mut stmt = self.conn.prepare(
            "SELECT id, model_id, version, action, detail, created_at FROM model_events
             WHERE model_id = ?1 ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map(params![model_id], |row| {
            Ok(ModelEvent {
                id: row.get(0)?,
                model_id: row.get(1)?,
                version: row.get(2)?,
                action: row.get(3)?,
                detail: row.get(4)?,
                created_at: row.get(5)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    fn add_model_event(
        &self,
        model_id: &str,
        version: Option<i64>,
        action: &str,
        detail: &str,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO model_events (id, model_id, version, action, detail, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![new_id(), model_id, version, action, detail, now()],
        )?;
        Ok(())
    }

    pub fn list_pipelines(&self) -> Result<Vec<Pipeline>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, definition_json, schedule, enabled, created_at FROM pipelines ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let definition_raw: String = row.get(2)?;
            let enabled: i64 = row.get(4)?;
            Ok(Pipeline {
                id: row.get(0)?,
                name: row.get(1)?,
                definition: serde_json::from_str(&definition_raw).unwrap_or(json!({})),
                schedule: row.get(3)?,
                enabled: enabled == 1,
                created_at: row.get(5)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn save_pipeline(
        &self,
        name: &str,
        definition: &Value,
        schedule: Option<&str>,
    ) -> Result<Pipeline> {
        let pipeline = Pipeline {
            id: new_id(),
            name: name.to_string(),
            definition: definition.clone(),
            schedule: schedule.map(|s| s.to_string()),
            enabled: true,
            created_at: now(),
        };
        self.conn.execute(
            "INSERT INTO pipelines (id, name, definition_json, schedule, enabled, created_at)
             VALUES (?1, ?2, ?3, ?4, 1, ?5)",
            params![
                pipeline.id,
                pipeline.name,
                pipeline.definition.to_string(),
                pipeline.schedule,
                pipeline.created_at
            ],
        )?;
        Ok(pipeline)
    }

    pub fn get_pipeline(&self, id: &str) -> Result<Pipeline> {
        self.list_pipelines()?
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| EngineError::msg("pipeline não encontrado"))
    }

    pub fn start_pipeline_run(&self, pipeline_id: &str) -> Result<PipelineRun> {
        let run = PipelineRun {
            id: new_id(),
            pipeline_id: pipeline_id.to_string(),
            status: "running".into(),
            log: String::new(),
            started_at: now(),
            finished_at: None,
        };
        self.conn.execute(
            "INSERT INTO pipeline_runs (id, pipeline_id, status, log, started_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![run.id, run.pipeline_id, run.status, run.log, run.started_at],
        )?;
        Ok(run)
    }

    pub fn finish_pipeline_run(&self, id: &str, status: &str, log: &str) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE pipeline_runs SET status = ?1, log = ?2, finished_at = ?3 WHERE id = ?4",
            params![status, log, now(), id],
        )?;
        if changed == 0 {
            return Err(EngineError::msg("execução de pipeline não encontrada"));
        }
        Ok(())
    }

    pub fn list_pipeline_runs(&self, pipeline_id: Option<&str>) -> Result<Vec<PipelineRun>> {
        let mut runs = Vec::new();
        if let Some(pipeline_id) = pipeline_id {
            let mut stmt = self.conn.prepare(
                "SELECT id, pipeline_id, status, log, started_at, finished_at FROM pipeline_runs
                 WHERE pipeline_id = ?1 ORDER BY started_at DESC",
            )?;
            let rows = stmt.query_map(params![pipeline_id], map_pipeline_run)?;
            runs.extend(rows.filter_map(|r| r.ok()));
        } else {
            let mut stmt = self.conn.prepare(
                "SELECT id, pipeline_id, status, log, started_at, finished_at FROM pipeline_runs
                 ORDER BY started_at DESC",
            )?;
            let rows = stmt.query_map([], map_pipeline_run)?;
            runs.extend(rows.filter_map(|r| r.ok()));
        }
        Ok(runs)
    }

    pub fn list_deployments(&self) -> Result<Vec<Deployment>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, model_id, version, name, status, endpoint, created_at FROM deployments ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Deployment {
                id: row.get(0)?,
                model_id: row.get(1)?,
                version: row.get(2)?,
                name: row.get(3)?,
                status: row.get(4)?,
                endpoint: row.get(5)?,
                created_at: row.get(6)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn create_deployment(
        &self,
        model_id: &str,
        version: i64,
        name: &str,
        endpoint: &str,
    ) -> Result<Deployment> {
        let model = self.get_model(model_id)?;
        if !model.versions.iter().any(|item| item.version == version) {
            return Err(EngineError::msg("versão não encontrada"));
        }
        let deployment = Deployment {
            id: new_id(),
            model_id: model_id.to_string(),
            version,
            name: name.to_string(),
            status: "online".into(),
            endpoint: endpoint.to_string(),
            created_at: now(),
        };
        self.conn.execute(
            "INSERT INTO deployments (id, model_id, version, name, status, endpoint, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                deployment.id,
                deployment.model_id,
                deployment.version,
                deployment.name,
                deployment.status,
                deployment.endpoint,
                deployment.created_at
            ],
        )?;
        self.add_model_event(
            model_id,
            Some(version),
            "deploy",
            &format!("deploy {name} publicado"),
        )?;
        Ok(deployment)
    }

    pub fn get_deployment(&self, id: &str) -> Result<Deployment> {
        self.list_deployments()?
            .into_iter()
            .find(|d| d.id == id)
            .ok_or_else(|| EngineError::msg("deploy não encontrado"))
    }

    pub fn save_drift(
        &self,
        deployment_id: &str,
        score: f64,
        detail: &Value,
    ) -> Result<DriftReport> {
        self.get_deployment(deployment_id)?;
        let report = DriftReport {
            id: new_id(),
            deployment_id: deployment_id.to_string(),
            score,
            detail: detail.clone(),
            created_at: now(),
        };
        self.conn.execute(
            "INSERT INTO drift_reports (id, deployment_id, score, detail_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                report.id,
                report.deployment_id,
                report.score,
                report.detail.to_string(),
                report.created_at
            ],
        )?;
        Ok(report)
    }

    pub fn list_drift(&self, deployment_id: Option<&str>) -> Result<Vec<DriftReport>> {
        let mut reports = Vec::new();
        if let Some(deployment_id) = deployment_id {
            let mut stmt = self.conn.prepare(
                "SELECT id, deployment_id, score, detail_json, created_at FROM drift_reports
                 WHERE deployment_id = ?1 ORDER BY created_at DESC",
            )?;
            let rows = stmt.query_map(params![deployment_id], map_drift)?;
            reports.extend(rows.filter_map(|r| r.ok()));
        } else {
            let mut stmt = self.conn.prepare(
                "SELECT id, deployment_id, score, detail_json, created_at FROM drift_reports
                 ORDER BY created_at DESC",
            )?;
            let rows = stmt.query_map([], map_drift)?;
            reports.extend(rows.filter_map(|r| r.ok()));
        }
        Ok(reports)
    }

    pub fn save_connection(&self, name: &str, engine: &str, url: &str) -> Result<SqlConnection> {
        let connection = SqlConnection {
            id: new_id(),
            name: name.to_string(),
            engine: engine.to_string(),
            url: url.to_string(),
            created_at: now(),
        };
        self.conn.execute(
            "INSERT INTO sql_connections (id, name, engine, url, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                connection.id,
                connection.name,
                connection.engine,
                connection.url,
                connection.created_at
            ],
        )?;
        Ok(connection)
    }

    pub fn list_connections(&self) -> Result<Vec<SqlConnection>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, engine, url, created_at FROM sql_connections ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SqlConnection {
                id: row.get(0)?,
                name: row.get(1)?,
                engine: row.get(2)?,
                url: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn get_connection(&self, id: &str) -> Result<SqlConnection> {
        self.list_connections()?
            .into_iter()
            .find(|c| c.id == id)
            .ok_or_else(|| EngineError::msg("conexão não encontrada"))
    }

    pub fn list_chats(&self) -> Result<Vec<Chat>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, mode, model, project_path, created_at, updated_at, branch FROM chats ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Chat {
                id: row.get(0)?,
                title: row.get(1)?,
                mode: row.get(2)?,
                model: row.get(3)?,
                project_path: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
                branch: row.get(7)?,
            })
        })?;
        Ok(rows.filter_map(|row| row.ok()).collect())
    }

    pub fn create_chat(
        &self,
        title: &str,
        mode: &str,
        model: &str,
        project_path: Option<&str>,
        branch: Option<&str>,
    ) -> Result<Chat> {
        let chat = Chat {
            id: new_id(),
            title: if title.trim().is_empty() {
                "New chat".into()
            } else {
                title.trim().to_string()
            },
            mode: mode.to_string(),
            model: model.to_string(),
            project_path: project_path.map(|value| value.to_string()),
            branch: branch.map(|value| value.to_string()),
            created_at: now(),
            updated_at: now(),
        };
        self.conn.execute(
            "INSERT INTO chats (id, title, mode, model, project_path, created_at, updated_at, branch) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                chat.id,
                chat.title,
                chat.mode,
                chat.model,
                chat.project_path,
                chat.created_at,
                chat.updated_at,
                chat.branch
            ],
        )?;
        Ok(chat)
    }

    pub fn get_chat(&self, id: &str) -> Result<Chat> {
        self.conn
            .query_row(
                "SELECT id, title, mode, model, project_path, created_at, updated_at, branch FROM chats WHERE id = ?1",
                params![id],
                |row| {
                    Ok(Chat {
                        id: row.get(0)?,
                        title: row.get(1)?,
                        mode: row.get(2)?,
                        model: row.get(3)?,
                        project_path: row.get(4)?,
                        created_at: row.get(5)?,
                        updated_at: row.get(6)?,
                        branch: row.get(7)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| EngineError::msg("chat não encontrado"))
    }

    pub fn set_chat_branch(&self, id: &str, branch: &str) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE chats SET branch = ?1 WHERE id = ?2",
            params![branch, id],
        )?;
        if changed == 0 {
            return Err(EngineError::msg("chat não encontrado"));
        }
        Ok(())
    }

    pub fn set_chat_model(&self, id: &str, model: &str) -> Result<Chat> {
        self.get_chat(id)?;
        self.conn.execute(
            "UPDATE chats SET model = ?1, updated_at = ?2 WHERE id = ?3",
            params![model, now(), id],
        )?;
        self.get_chat(id)
    }

    pub fn list_messages(&self, chat_id: &str) -> Result<Vec<ChatMessage>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, chat_id, role, text, created_at FROM chat_messages WHERE chat_id = ?1 ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![chat_id], |row| {
            Ok(ChatMessage {
                id: row.get(0)?,
                chat_id: row.get(1)?,
                role: row.get(2)?,
                text: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?;
        Ok(rows.filter_map(|row| row.ok()).collect())
    }

    pub fn add_message(&self, chat_id: &str, role: &str, text: &str) -> Result<ChatMessage> {
        self.get_chat(chat_id)?;
        let message = ChatMessage {
            id: new_id(),
            chat_id: chat_id.to_string(),
            role: role.to_string(),
            text: text.to_string(),
            created_at: now(),
        };
        self.conn.execute(
            "INSERT INTO chat_messages (id, chat_id, role, text, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![message.id, message.chat_id, message.role, message.text, message.created_at],
        )?;
        let title = if role == "user" {
            text.chars().take(48).collect::<String>()
        } else {
            self.get_chat(chat_id)?.title
        };
        self.conn.execute(
            "UPDATE chats SET title = CASE WHEN title IN ('Novo chat', 'New chat') AND ?1 = 'user' THEN ?2 ELSE title END, updated_at = ?3 WHERE id = ?4",
            params![role, title, now(), chat_id],
        )?;
        Ok(message)
    }

    pub fn list_channels(&self) -> Result<Vec<Channel>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, name, status, detail, created_at FROM channels ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Channel {
                id: row.get(0)?,
                kind: row.get(1)?,
                name: row.get(2)?,
                status: row.get(3)?,
                detail: row.get(4)?,
                created_at: row.get(5)?,
            })
        })?;
        Ok(rows.filter_map(|row| row.ok()).collect())
    }

    pub fn connect_channel(&self, kind: &str, name: &str, detail: &str) -> Result<Channel> {
        let channel = Channel {
            id: new_id(),
            kind: kind.to_string(),
            name: name.to_string(),
            status: "connected".into(),
            detail: detail.to_string(),
            created_at: now(),
        };
        self.conn.execute(
            "INSERT INTO channels (id, kind, name, status, detail, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                channel.id,
                channel.kind,
                channel.name,
                channel.status,
                channel.detail,
                channel.created_at
            ],
        )?;
        Ok(channel)
    }

    pub fn list_providers(&self) -> Result<Vec<Provider>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, name, base_url, api_key, model, protocol, active, enabled, created_at FROM providers ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let api_key: String = row.get(4)?;
            Ok(Provider {
                id: row.get(0)?,
                kind: row.get(1)?,
                name: row.get(2)?,
                base_url: row.get(3)?,
                model: row.get(5)?,
                protocol: row.get(6)?,
                has_key: !api_key.is_empty(),
                active: row.get::<_, i64>(7)? == 1,
                enabled: row.get::<_, i64>(8)? == 1,
                created_at: row.get(9)?,
            })
        })?;
        Ok(rows.filter_map(|row| row.ok()).collect())
    }

    pub fn provider_by_name(&self, name: &str) -> Result<Option<ProviderAuth>> {
        self.conn
            .query_row(
                "SELECT id, kind, name, base_url, api_key, model, protocol FROM providers WHERE name = ?1 AND enabled = 1",
                params![name],
                |row| {
                    Ok(ProviderAuth {
                        id: row.get(0)?,
                        kind: row.get(1)?,
                        name: row.get(2)?,
                        base_url: row.get(3)?,
                        api_key: row.get(4)?,
                        model: row.get(5)?,
                        protocol: row.get(6)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn save_provider(
        &self,
        kind: &str,
        name: &str,
        base_url: &str,
        api_key: &str,
        model: &str,
        protocol: &str,
    ) -> Result<Provider> {
        let existing: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM providers WHERE name = ?1",
                params![name],
                |row| row.get(0),
            )
            .optional()?;
        let id = existing.unwrap_or_else(new_id);
        self.conn.execute("UPDATE providers SET active = 0", [])?;
        self.conn.execute(
            "INSERT INTO providers (id, kind, name, base_url, api_key, model, protocol, active, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8)
             ON CONFLICT(id) DO UPDATE SET
               kind = excluded.kind,
               name = excluded.name,
               base_url = excluded.base_url,
               api_key = CASE WHEN excluded.api_key = '' THEN providers.api_key ELSE excluded.api_key END,
               model = excluded.model,
               protocol = excluded.protocol,
               active = 1",
            params![id, kind, name, base_url, api_key, model, protocol, now()],
        )?;
        self.list_providers()?
            .into_iter()
            .find(|item| item.id == id)
            .ok_or_else(|| EngineError::msg("provider não encontrado"))
    }

    pub fn activate_provider(&self, id: &str) -> Result<Provider> {
        let exists: Option<i64> = self
            .conn
            .query_row("SELECT 1 FROM providers WHERE id = ?1", params![id], |_| {
                Ok(1)
            })
            .optional()?;
        if exists.is_none() {
            return Err(EngineError::msg("provider não encontrado"));
        }
        self.conn.execute("UPDATE providers SET active = 0", [])?;
        let changed = self
            .conn
            .execute("UPDATE providers SET active = 1 WHERE id = ?1", params![id])?;
        if changed == 0 {
            return Err(EngineError::msg("provider não encontrado"));
        }
        self.list_providers()?
            .into_iter()
            .find(|item| item.id == id)
            .ok_or_else(|| EngineError::msg("provider não encontrado"))
    }

    pub fn delete_provider(&self, id: &str) -> Result<()> {
        let changed = self
            .conn
            .execute("DELETE FROM providers WHERE id = ?1", params![id])?;
        if changed == 0 {
            return Err(EngineError::msg("provider não encontrado"));
        }
        Ok(())
    }

    pub fn set_provider_enabled(&self, id: &str, enabled: bool) -> Result<Provider> {
        let changed = self.conn.execute(
            "UPDATE providers SET enabled = ?1 WHERE id = ?2",
            params![if enabled { 1 } else { 0 }, id],
        )?;
        if changed == 0 {
            return Err(EngineError::msg("provider não encontrado"));
        }
        self.list_providers()?
            .into_iter()
            .find(|item| item.id == id)
            .ok_or_else(|| EngineError::msg("provider não encontrado"))
    }

    pub fn provider_auth(&self, id: &str) -> Result<ProviderAuth> {
        self.conn
            .query_row(
                "SELECT id, kind, name, base_url, api_key, model, protocol FROM providers WHERE id = ?1",
                params![id],
                |row| {
                    Ok(ProviderAuth {
                        id: row.get(0)?,
                        kind: row.get(1)?,
                        name: row.get(2)?,
                        base_url: row.get(3)?,
                        api_key: row.get(4)?,
                        model: row.get(5)?,
                        protocol: row.get(6)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| EngineError::msg("provider não encontrado"))
    }

    pub fn record_provider_usage(
        &self,
        id: &str,
        tokens: i64,
        limit: Option<i64>,
        remaining: Option<i64>,
    ) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE providers SET
               tokens_used = tokens_used + ?1,
               usage_limit = COALESCE(?2, usage_limit),
               usage_remaining = COALESCE(?3, usage_remaining)
             WHERE id = ?4",
            params![tokens.max(0), limit, remaining, id],
        )?;
        if changed == 0 {
            return Err(EngineError::msg("provider não encontrado"));
        }
        Ok(())
    }

    pub fn list_provider_usage(&self) -> Result<Vec<ProviderUsageRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, name, base_url, api_key, model, protocol, active, enabled, created_at,
                    tokens_used, usage_limit, usage_remaining
             FROM providers WHERE enabled = 1 ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let api_key: String = row.get(4)?;
            Ok((
                Provider {
                    id: row.get(0)?,
                    kind: row.get(1)?,
                    name: row.get(2)?,
                    base_url: row.get(3)?,
                    model: row.get(5)?,
                    protocol: row.get(6)?,
                    has_key: !api_key.is_empty(),
                    active: row.get::<_, i64>(7)? == 1,
                    enabled: row.get::<_, i64>(8)? == 1,
                    created_at: row.get(9)?,
                },
                row.get::<_, i64>(10).unwrap_or(0),
                row.get::<_, Option<i64>>(11)?,
                row.get::<_, Option<i64>>(12)?,
            ))
        })?;
        Ok(rows.filter_map(|row| row.ok()).collect())
    }

    pub fn enabled_provider_auth(&self) -> Result<Vec<ProviderAuth>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, name, base_url, api_key, model, protocol FROM providers WHERE enabled = 1",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ProviderAuth {
                id: row.get(0)?,
                kind: row.get(1)?,
                name: row.get(2)?,
                base_url: row.get(3)?,
                api_key: row.get(4)?,
                model: row.get(5)?,
                protocol: row.get(6)?,
            })
        })?;
        Ok(rows.filter_map(|row| row.ok()).collect())
    }

    pub fn list_repo_host_auth(&self) -> Result<Vec<RepoHostAuth>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, name, base_url, token, account, refresh_token, token_expires_at FROM repo_hosts ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(RepoHostAuth {
                id: row.get(0)?,
                kind: row.get(1)?,
                name: row.get(2)?,
                base_url: row.get(3)?,
                token: row.get(4)?,
                account: row.get(5)?,
                refresh_token: row.get(6)?,
                token_expires_at: row.get(7)?,
            })
        })?;
        Ok(rows.filter_map(|row| row.ok()).collect())
    }

    pub fn list_repo_hosts(&self) -> Result<Vec<RepoHost>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, name, base_url, token, account, created_at FROM repo_hosts ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let token: String = row.get(4)?;
            Ok(RepoHost {
                id: row.get(0)?,
                kind: row.get(1)?,
                name: row.get(2)?,
                base_url: row.get(3)?,
                account: row.get(5)?,
                has_token: !token.is_empty(),
                created_at: row.get(6)?,
            })
        })?;
        Ok(rows.filter_map(|row| row.ok()).collect())
    }

    pub fn repo_host_auth(&self, id: &str) -> Result<RepoHostAuth> {
        self.conn
            .query_row(
                "SELECT id, kind, name, base_url, token, account, refresh_token, token_expires_at FROM repo_hosts WHERE id = ?1",
                params![id],
                |row| {
                    Ok(RepoHostAuth {
                        id: row.get(0)?,
                        kind: row.get(1)?,
                        name: row.get(2)?,
                        base_url: row.get(3)?,
                        token: row.get(4)?,
                        account: row.get(5)?,
                        refresh_token: row.get(6)?,
                        token_expires_at: row.get(7)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| EngineError::msg("conexão de repositório não encontrada"))
    }

    pub fn save_repo_host(
        &self,
        kind: &str,
        name: &str,
        base_url: &str,
        token: &str,
        account: &str,
    ) -> Result<RepoHost> {
        let existing: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM repo_hosts WHERE kind = ?1 AND base_url = ?2",
                params![kind, base_url],
                |row| row.get(0),
            )
            .optional()?;
        let id = existing.unwrap_or_else(new_id);
        self.conn.execute(
            "INSERT INTO repo_hosts (id, kind, name, base_url, token, account, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               token = CASE WHEN excluded.token = '' THEN repo_hosts.token ELSE excluded.token END,
               account = excluded.account",
            params![id, kind, name, base_url, token, account, now()],
        )?;
        self.list_repo_hosts()?
            .into_iter()
            .find(|item| item.id == id)
            .ok_or_else(|| EngineError::msg("conexão de repositório não encontrada"))
    }

    pub fn delete_repo_host(&self, id: &str) -> Result<()> {
        let changed = self
            .conn
            .execute("DELETE FROM repo_hosts WHERE id = ?1", params![id])?;
        if changed == 0 {
            return Err(EngineError::msg("conexão de repositório não encontrada"));
        }
        Ok(())
    }

    pub fn save_repo_host_tokens(
        &self,
        id: &str,
        token: &str,
        refresh_token: &str,
        token_expires_at: i64,
    ) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE repo_hosts SET token = ?1, refresh_token = ?2, token_expires_at = ?3 WHERE id = ?4",
            params![token, refresh_token, token_expires_at, id],
        )?;
        if changed == 0 {
            return Err(EngineError::msg("conexão de repositório não encontrada"));
        }
        Ok(())
    }

    pub fn repo_oauth_app(&self, kind: &str) -> Result<Option<RepoOAuthApp>> {
        self.conn
            .query_row(
                "SELECT kind, client_id, client_secret, slug, callback_base FROM repo_oauth_apps WHERE kind = ?1",
                params![kind],
                |row| {
                    Ok(RepoOAuthApp {
                        kind: row.get(0)?,
                        client_id: row.get(1)?,
                        client_secret: row.get(2)?,
                        slug: row.get(3)?,
                        callback_base: row.get(4)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn save_repo_oauth_app(&self, app: &RepoOAuthApp) -> Result<()> {
        self.conn.execute(
            "INSERT INTO repo_oauth_apps (kind, client_id, client_secret, slug, callback_base)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(kind) DO UPDATE SET
               client_id = excluded.client_id,
               client_secret = excluded.client_secret,
               slug = excluded.slug,
               callback_base = excluded.callback_base",
            params![
                app.kind,
                app.client_id,
                app.client_secret,
                app.slug,
                app.callback_base
            ],
        )?;
        Ok(())
    }

    pub fn has_repo_host_kind(&self, kind: &str) -> Result<bool> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM repo_hosts WHERE kind = ?1",
            params![kind],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    pub fn create_agent(
        &self,
        project_path: &str,
        title: &str,
        task: &str,
        provider: &str,
    ) -> Result<AgentRun> {
        let agent = AgentRun {
            id: new_id(),
            project_path: project_path.to_string(),
            title: title.to_string(),
            task: task.to_string(),
            provider: provider.to_string(),
            status: "running".into(),
            result: String::new(),
            files: Vec::new(),
            error: String::new(),
            created_at: now(),
            updated_at: now(),
        };
        self.conn.execute(
            "INSERT INTO agents (id, project_path, title, task, provider, status, result, files, error, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                agent.id,
                agent.project_path,
                agent.title,
                agent.task,
                agent.provider,
                agent.status,
                agent.result,
                "[]",
                agent.error,
                agent.created_at,
                agent.updated_at
            ],
        )?;
        Ok(agent)
    }

    pub fn list_agents(&self, project_path: &str) -> Result<Vec<AgentRun>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, project_path, title, task, provider, status, result, files, error, created_at, updated_at
             FROM agents ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], map_agent)?;
        let mut agents = Vec::new();
        for row in rows {
            let agent = row?;
            if crate::paths::same_path(&agent.project_path, project_path) {
                agents.push(agent);
            }
        }
        Ok(agents)
    }

    pub fn get_agent(&self, id: &str) -> Result<AgentRun> {
        self.conn
            .query_row(
                "SELECT id, project_path, title, task, provider, status, result, files, error, created_at, updated_at
                 FROM agents WHERE id = ?1",
                params![id],
                map_agent,
            )
            .optional()?
            .ok_or_else(|| EngineError::msg("agente não encontrado"))
    }

    pub fn finish_agent(
        &self,
        id: &str,
        status: &str,
        result: &str,
        files: &[String],
        error: &str,
    ) -> Result<AgentRun> {
        let files_json = serde_json::to_string(files).unwrap_or_else(|_| "[]".into());
        let changed = self.conn.execute(
            "UPDATE agents SET status = ?1, result = ?2, files = ?3, error = ?4, updated_at = ?5 WHERE id = ?6",
            params![status, result, files_json, error, now(), id],
        )?;
        if changed == 0 {
            return Err(EngineError::msg("agente não encontrado"));
        }
        self.get_agent(id)
    }
}

fn map_agent(row: &rusqlite::Row<'_>) -> rusqlite::Result<AgentRun> {
    let files_raw: String = row.get(7)?;
    Ok(AgentRun {
        id: row.get(0)?,
        project_path: row.get(1)?,
        title: row.get(2)?,
        task: row.get(3)?,
        provider: row.get(4)?,
        status: row.get(5)?,
        result: row.get(6)?,
        files: serde_json::from_str(&files_raw).unwrap_or_default(),
        error: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

fn map_pipeline_run(row: &rusqlite::Row<'_>) -> rusqlite::Result<PipelineRun> {
    Ok(PipelineRun {
        id: row.get(0)?,
        pipeline_id: row.get(1)?,
        status: row.get(2)?,
        log: row.get(3)?,
        started_at: row.get(4)?,
        finished_at: row.get(5)?,
    })
}

fn map_drift(row: &rusqlite::Row<'_>) -> rusqlite::Result<DriftReport> {
    let detail_raw: String = row.get(3)?;
    Ok(DriftReport {
        id: row.get(0)?,
        deployment_id: row.get(1)?,
        score: row.get(2)?,
        detail: serde_json::from_str(&detail_raw).unwrap_or(json!({})),
        created_at: row.get(4)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_experiments_and_hides_provider_keys() {
        let dir = std::env::temp_dir().join(format!("stillk-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open(&dir.join("stillk.db")).unwrap();
        let experiment = store.create_experiment("baseline", None).unwrap();
        let run = store.start_run(&experiment.id, "run-a").unwrap();
        store.log_metric(&run.id, "accuracy", 0.9, 1).unwrap();
        store.finish_run(&run.id, "completed", None).unwrap();
        let listed = store.list_runs(Some(&experiment.id)).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].status, "completed");
        assert!(store.finish_run("missing", "completed", None).is_err());

        store
            .save_provider(
                "openai",
                "lab",
                "https://api.openai.com/v1",
                "secret-key",
                "gpt",
                "openai",
            )
            .unwrap();
        let providers = store.list_providers().unwrap();
        let encoded = serde_json::to_string(&providers).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(providers.len(), 1);
        assert!(providers[0].has_key);
        assert!(!encoded.contains("secret-key"));
    }

    fn temp_store(name: &str) -> (std::path::PathBuf, Store) {
        let dir = std::env::temp_dir().join(format!(
            "stillk-store-{}-{}-{}",
            std::process::id(),
            name,
            Uuid::new_v4()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open(&dir.join("stillk.db")).unwrap();
        (dir, store)
    }

    #[test]
    fn persists_chat_messages_and_model() {
        let (dir, store) = temp_store("chat");
        let chat = store
            .create_chat(
                "New chat",
                "project",
                "lab",
                Some("C:/work/iris"),
                Some("main"),
            )
            .unwrap();
        store
            .add_message(&chat.id, "user", "qual o baseline?")
            .unwrap();
        store
            .add_message(&chat.id, "assistant", "logreg com lr 0.1")
            .unwrap();
        store.set_chat_model(&chat.id, "lab-2").unwrap();
        store.set_chat_branch(&chat.id, "exp").unwrap();
        let loaded = store.get_chat(&chat.id).unwrap();
        let messages = store.list_messages(&chat.id).unwrap();
        let listed = store.list_chats().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(loaded.title, "qual o baseline?");
        assert_eq!(loaded.model, "lab-2");
        assert_eq!(loaded.branch.as_deref(), Some("exp"));
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, "user");
        assert_eq!(listed[0].id, chat.id);
        assert!(store.get_chat("missing").is_err());
        let missing_branch = store.set_chat_branch("missing", "exp").unwrap_err();
        assert!(missing_branch.to_string().contains("chat não encontrado"));
    }

    #[test]
    fn persists_model_stage_changes() {
        let (dir, store) = temp_store("stage");
        let model = store.create_model("iris-logreg", "classification").unwrap();
        let version = store
            .register_version(
                &model.id,
                None,
                &json!({"accuracy": 0.96}),
                "artifacts/model.json",
                Some("initial"),
            )
            .unwrap();
        store
            .set_stage(&model.id, version.version, "production")
            .unwrap();
        let loaded = store.get_model(&model.id).unwrap();
        let history = store.model_history(&model.id).unwrap();
        store
            .set_stage(&model.id, version.version, "archived")
            .unwrap();
        store
            .set_stage(&model.id, version.version, "staging")
            .unwrap();
        let invalid = store
            .set_stage(&model.id, version.version, "shadow")
            .unwrap_err();
        let restored = store.get_model(&model.id).unwrap();
        let missing = store.set_stage(&model.id, 99, "production").unwrap_err();
        let missing_model = store.get_model("missing");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(loaded.versions[0].stage, "production");
        assert!(history.iter().any(|event| event.action == "stage"));
        assert!(missing_model.is_err());
        assert!(missing.to_string().contains("versão"));
        assert!(invalid.to_string().contains("estágio"));
        assert_eq!(restored.versions[0].stage, "staging");
    }

    #[test]
    fn persists_pipelines_and_runs() {
        let (dir, store) = temp_store("pipeline");
        let pipeline = store
            .save_pipeline(
                "treino-iris",
                &json!({"steps": [{"name": "perfil", "kind": "profile", "dataset": "data/iris.csv"}]}),
                Some("every 60m"),
            )
            .unwrap();
        let run = store.start_pipeline_run(&pipeline.id).unwrap();
        store
            .finish_pipeline_run(&run.id, "completed", "perfil ok")
            .unwrap();
        let listed = store.list_pipelines().unwrap();
        let loaded = store.get_pipeline(&pipeline.id).unwrap();
        let runs = store.list_pipeline_runs(Some(&pipeline.id)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(listed.len(), 1);
        assert_eq!(loaded.schedule.as_deref(), Some("every 60m"));
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, "completed");
        assert_eq!(runs[0].log, "perfil ok");
        assert!(store.get_pipeline("missing").is_err());
        assert!(store.finish_pipeline_run("missing", "failed", "").is_err());
    }

    #[test]
    fn rejects_tracking_writes_for_missing_records() {
        let (dir, store) = temp_store("missing-writes");
        let experiment = store.create_experiment("baseline", None).unwrap();
        let run = store.start_run(&experiment.id, "run-a").unwrap();
        let model = store.create_model("iris-logreg", "classification").unwrap();
        store
            .register_version(
                &model.id,
                Some(&run.id),
                &json!({"accuracy": 0.9}),
                "artifacts/model.json",
                None,
            )
            .unwrap();

        let missing_experiment = store.start_run("missing", "run-b").unwrap_err();
        let missing_param = store.log_param("missing", "lr", "0.1").unwrap_err();
        let missing_metric = store.log_metric("missing", "accuracy", 0.9, 1).unwrap_err();
        let missing_artifact = store
            .log_artifact("missing", "model", "artifacts/model.json", "file")
            .unwrap_err();
        let missing_model = store
            .register_version("missing", None, &json!({}), "artifacts/model.json", None)
            .unwrap_err();
        let missing_run = store
            .register_version(
                &model.id,
                Some("missing"),
                &json!({}),
                "artifacts/model.json",
                None,
            )
            .unwrap_err();
        let missing_deploy = store
            .create_deployment("missing", 1, "api", "/api/infer")
            .unwrap_err();
        let missing_version = store
            .create_deployment(&model.id, 99, "api", "/api/infer")
            .unwrap_err();
        let _ = std::fs::remove_dir_all(&dir);

        assert!(missing_experiment.to_string().contains("experimento"));
        assert!(missing_param.to_string().contains("run"));
        assert!(missing_metric.to_string().contains("run"));
        assert!(missing_artifact.to_string().contains("run"));
        assert!(missing_model.to_string().contains("modelo"));
        assert!(missing_run.to_string().contains("run"));
        assert!(missing_deploy.to_string().contains("modelo"));
        assert!(missing_version.to_string().contains("versão"));
    }

    #[test]
    fn rejects_missing_chat_branch_and_agent_finish() {
        let (dir, store) = temp_store("missing-chat-agent");
        let chat = store
            .create_chat(
                "New chat",
                "project",
                "lab",
                Some("C:/work/iris"),
                Some("main"),
            )
            .unwrap();
        store.set_chat_branch(&chat.id, "exp").unwrap();
        let agent = store
            .create_agent("C:/work/iris", "baseline", "compare models", "lab")
            .unwrap();
        let finished = store
            .finish_agent(&agent.id, "done", "ok", &[], "")
            .unwrap();
        let missing_chat = store.set_chat_branch("missing", "exp").unwrap_err();
        let missing_agent = store
            .finish_agent("missing", "done", "", &[], "")
            .unwrap_err();
        let loaded = store.get_chat(&chat.id).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(loaded.branch.as_deref(), Some("exp"));
        assert_eq!(finished.status, "done");
        assert!(missing_chat.to_string().contains("chat não encontrado"));
        assert!(missing_agent.to_string().contains("agente não encontrado"));
    }

    #[test]
    fn missing_provider_activation_keeps_the_active_provider() {
        let (dir, store) = temp_store("activate-missing");
        let saved = store
            .save_provider(
                "openai",
                "lab",
                "https://api.openai.com/v1",
                "secret-key",
                "gpt",
                "openai",
            )
            .unwrap();
        store.activate_provider(&saved.id).unwrap();
        let missing = store.activate_provider("missing").unwrap_err();
        let providers = store.list_providers().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(missing.to_string().contains("provider não encontrado"));
        assert_eq!(providers.len(), 1);
        assert!(providers[0].active);
    }

    #[test]
    fn rejects_missing_history_drift_and_provider_usage() {
        let (dir, store) = temp_store("missing-history");
        let missing_history = store.model_history("missing").unwrap_err();
        let missing_drift = store
            .save_drift("missing", 0.2, &json!({"score": 0.2}))
            .unwrap_err();
        let missing_usage = store
            .record_provider_usage("missing", 12, None, None)
            .unwrap_err();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(missing_history
            .to_string()
            .contains("modelo não encontrado"));
        assert!(missing_drift.to_string().contains("deploy não encontrado"));
        assert!(missing_usage
            .to_string()
            .contains("provider não encontrado"));
    }

    #[test]
    fn missing_provider_and_repo_host_lookups_stay_not_found() {
        let (dir, store) = temp_store("missing-auth");
        let missing_provider = store.provider_auth("missing").unwrap_err();
        let missing_host = store.repo_host_auth("missing").unwrap_err();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(missing_provider
            .to_string()
            .contains("provider não encontrado"));
        assert!(missing_host
            .to_string()
            .contains("conexão de repositório não encontrada"));
    }
}
