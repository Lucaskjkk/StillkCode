mod agents;
mod oauth;
mod providers;
mod repos;
mod terminal;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use clap::Parser;
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{json, Value};
use stillk_engine::copilot;
use stillk_engine::dataset;
use stillk_engine::files;
use stillk_engine::git;
use stillk_engine::notebook;
use stillk_engine::projects::{self, CreateProject};
use stillk_engine::runtime;
use stillk_engine::sql;
use stillk_engine::store::{ProviderAuth, Store};
use stillk_engine::venv;
use stillk_engine::EngineError;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug, Clone)]
pub struct Args {
    #[arg(long, default_value = "127.0.0.1")]
    pub host: String,
    #[arg(long, default_value_t = 7420)]
    pub port: u16,
    #[arg(long)]
    pub workspace: Option<PathBuf>,
    #[arg(long)]
    pub web: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub workspace: Option<PathBuf>,
    pub web: Option<PathBuf>,
}

impl From<Args> for ServerConfig {
    fn from(args: Args) -> Self {
        Self {
            host: args.host,
            port: args.port,
            workspace: args.workspace,
            web: args.web,
        }
    }
}

#[derive(Clone)]
pub(crate) struct AppState {
    inner: Arc<Mutex<Inner>>,
}

pub(crate) struct Inner {
    data_dir: PathBuf,
    workspace: PathBuf,
    store: Store,
    base_url: String,
    oauth_base: String,
    oauth: HashMap<String, oauth::Session>,
}

struct ApiError(EngineError);

impl From<EngineError> for ApiError {
    fn from(value: EngineError) -> Self {
        Self(value)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = api_status(&self.0);
        (status, Json(json!({ "error": self.0.to_string() }))).into_response()
    }
}

fn api_status(error: &EngineError) -> StatusCode {
    if matches!(error, EngineError::Io(err) if err.kind() == std::io::ErrorKind::NotFound) {
        return StatusCode::NOT_FOUND;
    }
    if is_missing_resource(&error.to_string()) {
        StatusCode::NOT_FOUND
    } else {
        StatusCode::BAD_REQUEST
    }
}

fn is_missing_resource(message: &str) -> bool {
    const MISSING: &[&str] = &["não encontrado", "não encontrada", "célula inexistente"];
    MISSING.iter().any(|needle| message.contains(needle))
}

type ApiResult<T> = Result<Json<T>, ApiError>;

pub fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::from_default_env().add_directive("stillk=info".parse().expect("directive")),
        )
        .try_init();
}

pub async fn serve_cli() -> anyhow::Result<()> {
    init_tracing();
    serve(Args::parse().into()).await
}

pub struct BoundServer {
    addr: SocketAddr,
    listener: tokio::net::TcpListener,
    app: Router,
}

impl BoundServer {
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub async fn run(self) -> anyhow::Result<()> {
        axum::serve(self.listener, self.app).await?;
        Ok(())
    }
}

pub async fn serve(config: ServerConfig) -> anyhow::Result<()> {
    bind(config).await?.run().await
}

pub async fn bind(config: ServerConfig) -> anyhow::Result<BoundServer> {
    let data_dir = default_data_dir();
    std::fs::create_dir_all(&data_dir)?;
    let store = Store::open(&data_dir.join("stillk.db"))?;
    let workspace = config
        .workspace
        .clone()
        .unwrap_or_else(|| default_workspace(&data_dir));
    std::fs::create_dir_all(&workspace)?;
    seed_sample(&workspace, &store)?;
    projects::open_existing(&store, &workspace)?;

    let oauth_port = bind_oauth_port(&data_dir).await?;
    let state = AppState {
        inner: Arc::new(Mutex::new(Inner {
            data_dir,
            workspace,
            store,
            base_url: format!("http://{}:{}", config.host, config.port),
            oauth_base: format!("http://127.0.0.1:{oauth_port}"),
            oauth: HashMap::new(),
        })),
    };

    let scheduler = state.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            let (root, due) = {
                let guard = scheduler.inner.lock();
                let due = runtime::due_pipelines(&guard.store).unwrap_or_default();
                (guard.workspace.clone(), due)
            };
            for pipeline_id in due {
                let started = {
                    let guard = scheduler.inner.lock();
                    runtime::begin_pipeline(&guard.store, &pipeline_id)
                };
                if let Ok((run_id, steps)) = started {
                    let root_clone = root.clone();
                    let executed = tokio::task::spawn_blocking(move || {
                        runtime::execute_pipeline_steps(&root_clone, &steps)
                    })
                    .await;
                    if let Ok((ok, log)) = executed {
                        let guard = scheduler.inner.lock();
                        let _ = guard.store.finish_pipeline_run(
                            &run_id,
                            if ok { "completed" } else { "failed" },
                            &log,
                        );
                    }
                }
            }
        }
    });

    let web_dir = config.web.clone().unwrap_or_else(default_web_dir);
    let index = web_dir.join("index.html");
    let mut app = Router::new()
        .route("/api/health", get(health))
        .route("/api/device", get(device_info))
        .route("/api/git/pull-request", get(git_pull_request))
        .route("/api/workspace", get(get_workspace).post(open_workspace))
        .route("/api/open/file", post(open_file))
        .route("/api/dialog/file", post(dialog_file))
        .route("/api/dialog/folder", post(dialog_folder))
        .route("/api/repos/connect", post(connect_repo))
        .route(
            "/api/repos/hosts",
            get(list_repo_hosts).post(connect_repo_host),
        )
        .route("/api/repos/oauth/start", post(start_repo_oauth))
        .route("/api/repos/oauth/{id}", get(repo_oauth_status))
        .route("/api/repos/oauth/{id}/open", post(open_repo_oauth))
        .route("/oauth/github/begin", get(oauth::github_begin))
        .route("/oauth/github/manifest", get(oauth::github_manifest))
        .route("/oauth/github/callback", get(oauth::github_callback))
        .route("/api/repos/pulls", get(list_repo_pulls))
        .route("/api/repos/issues", get(list_repo_issues))
        .route("/api/providers/usage", get(provider_usage))
        .route("/api/repos/hosts/{id}/repos", get(list_host_repos))
        .route("/api/repos/hosts/{id}/delete", post(delete_repo_host))
        .route("/api/projects", get(list_projects).post(create_project))
        .route("/api/files", get(list_files))
        .route("/api/files/read", get(read_file))
        .route("/api/files/write", post(write_file))
        .route("/api/files/create", post(create_file))
        .route("/api/files/delete", post(delete_file))
        .route("/api/git/status", get(git_status))
        .route("/api/git/diff", get(git_diff))
        .route("/api/git/log", get(git_log))
        .route("/api/git/commit", post(git_commit))
        .route("/api/venv", get(venv_info).post(venv_create))
        .route("/api/venv/install", post(venv_install))
        .route("/api/notebooks", get(list_notebooks))
        .route("/api/notebooks/load", get(load_notebook))
        .route("/api/notebooks/run", post(run_notebook))
        .route("/api/datasets", get(list_datasets))
        .route("/api/datasets/preview", get(preview_dataset))
        .route("/api/datasets/profile", get(profile_dataset))
        .route("/api/datasets/correlation", get(corr_dataset))
        .route("/api/datasets/distribution", get(dist_dataset))
        .route("/api/datasets/outliers", get(outlier_dataset))
        .route("/api/sql/connections", get(list_sql).post(save_sql))
        .route("/api/sql/query", post(run_sql))
        .route(
            "/api/experiments",
            get(list_experiments).post(create_experiment),
        )
        .route("/api/runs", get(list_runs).post(start_run))
        .route("/api/runs/{id}", get(get_run))
        .route("/api/runs/{id}/params", post(log_params))
        .route("/api/runs/{id}/metrics", post(log_metrics))
        .route("/api/runs/{id}/artifacts", post(log_artifact))
        .route("/api/runs/{id}/finish", post(finish_run))
        .route("/api/runs/compare", post(compare_runs))
        .route("/api/models", get(list_models).post(create_model))
        .route("/api/models/{id}", get(get_model))
        .route("/api/models/{id}/versions", post(register_version))
        .route("/api/models/{id}/versions/{version}/stage", post(set_stage))
        .route(
            "/api/models/{id}/versions/{version}/export",
            post(export_version),
        )
        .route("/api/models/{id}/history", get(model_history))
        .route("/api/pipelines", get(list_pipelines).post(save_pipeline))
        .route("/api/pipelines/{id}/run", post(run_pipeline))
        .route("/api/pipeline-runs", get(list_pipeline_runs))
        .route(
            "/api/deployments",
            get(list_deployments).post(create_deployment),
        )
        .route("/api/infer/{id}", post(infer))
        .route("/api/drift/check", post(check_drift))
        .route("/api/drift", get(list_drift))
        .route("/api/copilot/analyze", post(copilot_analyze))
        .route("/api/copilot/ask", post(copilot_ask))
        .route("/api/chats", get(list_chats).post(create_chat))
        .route("/api/chats/{id}", get(get_chat))
        .route("/api/chats/{id}/messages", post(post_chat_message))
        .route("/api/chats/{id}/model", post(set_chat_model))
        .route("/api/chats/{id}/branch", post(set_chat_branch))
        .route("/api/agents", get(list_agents).post(start_agents))
        .route("/api/agents/{id}", get(get_agent))
        .route("/api/agents/{id}/finish", post(finish_agent))
        .route("/api/channels", get(list_channels).post(connect_channel))
        .route("/api/providers/catalog", get(provider_catalog))
        .route("/api/providers", get(list_providers).post(save_provider))
        .route("/api/providers/{id}/activate", post(activate_provider))
        .route("/api/providers/{id}/enabled", post(set_provider_enabled))
        .route("/api/providers/{id}/check", post(check_provider))
        .route("/api/providers/{id}/delete", post(delete_provider))
        .route("/api/git/push", post(git_push))
        .route("/api/train/sample", post(train_sample))
        .route("/api/terminal", get(terminal_ws))
        .layer(CorsLayer::permissive())
        .with_state(state.clone());

    if index.exists() {
        app =
            app.fallback_service(ServeDir::new(&web_dir).not_found_service(ServeFile::new(index)));
    }

    let oauth_app = Router::new()
        .route("/oauth/github/begin", get(oauth::github_begin))
        .route("/oauth/github/manifest", get(oauth::github_manifest))
        .route("/oauth/github/callback", get(oauth::github_callback))
        .with_state(state.clone());
    let oauth_addr: SocketAddr = format!("127.0.0.1:{oauth_port}").parse()?;
    let oauth_listener = tokio::net::TcpListener::bind(oauth_addr).await?;
    tokio::spawn(async move {
        if let Err(error) = axum::serve(oauth_listener, oauth_app).await {
            tracing::error!("StillkCode oauth: {error}");
        }
    });

    let addr: SocketAddr = format!("{}:{}", config.host, config.port).parse()?;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let addr = listener.local_addr()?;
    state.inner.lock().base_url = format!("http://{addr}");
    tracing::info!("StillkCode em http://{addr}");
    Ok(BoundServer {
        addr,
        listener,
        app,
    })
}

async fn bind_oauth_port(data_dir: &Path) -> anyhow::Result<u16> {
    let preferred = oauth::choose_oauth_port(data_dir);
    for port in preferred..preferred.saturating_add(10) {
        if tokio::net::TcpListener::bind(("127.0.0.1", port))
            .await
            .is_ok()
        {
            oauth::save_oauth_port(data_dir, port);
            return Ok(port);
        }
    }
    anyhow::bail!("não foi possível abrir a porta de autorização")
}

fn default_data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("STILLK_HOME") {
        return PathBuf::from(dir);
    }
    dirs_home().join(".stillkcode")
}

fn dirs_home() -> PathBuf {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn default_workspace(data_dir: &Path) -> PathBuf {
    let sample = PathBuf::from("samples/iris-classifier");
    if sample.exists() {
        return sample.canonicalize().unwrap_or(sample);
    }
    data_dir.join("workspace")
}

fn default_web_dir() -> PathBuf {
    let dist = PathBuf::from("web/dist");
    if dist.exists() {
        dist
    } else {
        PathBuf::from("web")
    }
}

fn seed_sample(workspace: &Path, store: &Store) -> stillk_engine::Result<()> {
    if store.list_experiments()?.is_empty() {
        let experiment = store.create_experiment("iris-baseline", None)?;
        let run_a = store.start_run(&experiment.id, "logreg-lr-0.1")?;
        store.log_param(&run_a.id, "lr", "0.1")?;
        store.log_param(&run_a.id, "epochs", "40")?;
        for step in 0..12 {
            let loss = 1.1 * (-0.18 * step as f64).exp() + 0.08;
            let acc = 0.55 + 0.035 * step as f64;
            store.log_metric(&run_a.id, "loss", loss, step)?;
            store.log_metric(&run_a.id, "accuracy", acc.min(0.96), step)?;
        }
        store.finish_run(&run_a.id, "completed", Some("baseline"))?;
        let run_b = store.start_run(&experiment.id, "logreg-lr-0.03")?;
        store.log_param(&run_b.id, "lr", "0.03")?;
        store.log_param(&run_b.id, "epochs", "40")?;
        for step in 0..12 {
            let loss = 1.2 * (-0.12 * step as f64).exp() + 0.12;
            let acc = 0.5 + 0.03 * step as f64;
            store.log_metric(&run_b.id, "loss", loss, step)?;
            store.log_metric(&run_b.id, "accuracy", acc.min(0.91), step)?;
        }
        store.finish_run(&run_b.id, "completed", Some("lr menor"))?;
        let model = store.create_model("iris-logreg", "classification")?;
        let artifact = workspace.join("artifacts").join("model.json");
        if artifact.exists() {
            store.register_version(
                &model.id,
                Some(&run_a.id),
                &json!({"accuracy": 0.96, "loss": 0.11}),
                "artifacts/model.json",
                Some("initial export"),
            )?;
        }
    }
    if store.list_pipelines()?.is_empty() {
        store.save_pipeline(
            "treino-iris",
            &json!({
                "steps": [
                    {"name": "perfil", "kind": "profile", "dataset": "data/iris.csv"},
                    {"name": "treino", "kind": "train", "command": "train.py"}
                ]
            }),
            Some("every 60m"),
        )?;
    }
    Ok(())
}

async fn health() -> Json<Value> {
    Json(json!({"ok": true, "name": "StillkCode", "engine": "rust"}))
}

async fn device_info(State(state): State<AppState>) -> Json<Value> {
    let workspace = state.inner.lock().workspace.display().to_string();
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "local".into());
    Json(json!({
        "host": host,
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "workspace": workspace,
    }))
}

async fn git_pull_request(State(state): State<AppState>) -> Json<Value> {
    let workspace = state.inner.lock().workspace.clone();
    let output = tokio::task::spawn_blocking(move || {
        std::process::Command::new("gh")
            .args(["pr", "view", "--json", "title,url,state,number"])
            .current_dir(workspace)
            .output()
    })
    .await
    .ok()
    .and_then(|result| result.ok());
    let Some(output) = output else {
        return Json(json!({ "pull_request": null }));
    };
    if !output.status.success() {
        return Json(json!({ "pull_request": null }));
    }
    let parsed: Value = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
    Json(json!({ "pull_request": parsed }))
}

async fn get_workspace(State(state): State<AppState>) -> Json<Value> {
    let guard = state.inner.lock();
    Json(json!({
        "path": stillk_engine::paths::display_path(&guard.workspace),
        "data_dir": guard.data_dir.display().to_string(),
    }))
}

#[derive(Deserialize)]
struct OpenWorkspace {
    path: String,
}

async fn open_workspace(
    State(state): State<AppState>,
    Json(body): Json<OpenWorkspace>,
) -> ApiResult<Value> {
    let path = PathBuf::from(body.path.trim());
    if !path.is_dir() {
        return Err(EngineError::msg("pasta não encontrada").into());
    }
    let mut guard = state.inner.lock();
    let path = path.canonicalize().unwrap_or(path);
    projects::open_existing(&guard.store, &path)?;
    guard.workspace = path;
    git::init_if_needed(&guard.workspace)?;
    Ok(Json(
        json!({ "path": stillk_engine::paths::display_path(&guard.workspace) }),
    ))
}

#[derive(Deserialize)]
struct OpenFileBody {
    path: String,
}

async fn open_file(
    State(state): State<AppState>,
    Json(body): Json<OpenFileBody>,
) -> ApiResult<Value> {
    let path = PathBuf::from(body.path.trim());
    if !path.is_file() {
        return Err(EngineError::msg("arquivo não encontrado").into());
    }
    let path = path.canonicalize().unwrap_or(path);
    let parent = path
        .parent()
        .ok_or_else(|| EngineError::msg("arquivo sem pasta"))?
        .to_path_buf();
    let name = path
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut guard = state.inner.lock();
    projects::open_existing(&guard.store, &parent)?;
    guard.workspace = parent;
    git::init_if_needed(&guard.workspace)?;
    let file = files::read_for_editor(&guard.workspace, &name)?;
    Ok(Json(json!({
        "path": stillk_engine::paths::display_path(&guard.workspace),
        "file": name,
        "content": file.content,
        "language": file.language,
        "binary": file.binary,
        "truncated": file.truncated,
        "size": file.size,
    })))
}

async fn dialog_file() -> ApiResult<Value> {
    pick_dialog(false).await
}

async fn dialog_folder() -> ApiResult<Value> {
    pick_dialog(true).await
}

async fn pick_dialog(folder: bool) -> ApiResult<Value> {
    let picked = tokio::task::spawn_blocking(move || native_dialog(folder))
        .await
        .map_err(|err| EngineError::msg(err.to_string()))??;
    match picked {
        Some(path) => Ok(Json(json!({ "path": path }))),
        None => Ok(Json(json!({ "cancelled": true }))),
    }
}

fn native_dialog(folder: bool) -> stillk_engine::Result<Option<String>> {
    #[cfg(target_os = "macos")]
    {
        let script = if folder {
            "POSIX path of (choose folder with prompt \"Abrir pasta\")"
        } else {
            "POSIX path of (choose file with prompt \"Abrir arquivo\")"
        };
        let output = std::process::Command::new("osascript")
            .args(["-e", script])
            .output()
            .map_err(|err| EngineError::msg(format!("não foi possível abrir o seletor: {err}")))?;
        if !output.status.success() {
            return Ok(None);
        }
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if path.is_empty() {
            Ok(None)
        } else {
            Ok(Some(path))
        }
    }
    #[cfg(target_os = "windows")]
    {
        let script = if folder {
            "Add-Type -AssemblyName System.Windows.Forms; $dialog = New-Object System.Windows.Forms.FolderBrowserDialog; $dialog.Description = 'Abrir pasta'; if ($dialog.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { $dialog.SelectedPath }"
        } else {
            "Add-Type -AssemblyName System.Windows.Forms; $dialog = New-Object System.Windows.Forms.OpenFileDialog; $dialog.Title = 'Abrir arquivo'; $dialog.Filter = 'Todos os arquivos|*.*'; if ($dialog.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { $dialog.FileName }"
        };
        dialog_from_command("powershell", &["-NoProfile", "-STA", "-Command", script])
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut args = vec!["--file-selection"];
        if folder {
            args.push("--directory");
        }
        args.push("--title=StillkCode");
        dialog_from_command("zenity", &args)
    }
}

#[cfg(not(target_os = "macos"))]
fn dialog_from_command(program: &str, args: &[&str]) -> stillk_engine::Result<Option<String>> {
    let output = std::process::Command::new(program)
        .args(args)
        .output()
        .map_err(|err| EngineError::msg(format!("não foi possível abrir o seletor: {err}")))?;
    if !output.status.success() {
        return Ok(None);
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        Ok(None)
    } else {
        Ok(Some(path))
    }
}

#[derive(Deserialize)]
struct ConnectRepoBody {
    url: String,
    host_id: Option<String>,
}

async fn connect_repo(
    State(state): State<AppState>,
    Json(body): Json<ConnectRepoBody>,
) -> ApiResult<Value> {
    let public_url = repos::public_clone_url(body.url.trim());
    if public_url.is_empty() {
        return Err(EngineError::msg("informe a URL do repositório").into());
    }
    let host = if let Some(host_id) = body.host_id.as_deref() {
        Some(fresh_repo_host(&state, host_id).await?)
    } else {
        None
    };
    let (data_dir, clone_url) = {
        let guard = state.inner.lock();
        let clone_url = if let Some(host) = host.as_ref() {
            repos::authenticated_clone_url(&host.kind, &public_url, &host.token)
        } else {
            public_url.clone()
        };
        (guard.data_dir.clone(), clone_url)
    };
    let cloned =
        tokio::task::spawn_blocking(move || clone_repo(&data_dir, &clone_url, &public_url))
            .await
            .map_err(|err| EngineError::msg(err.to_string()))??;
    let mut guard = state.inner.lock();
    projects::open_existing(&guard.store, &cloned)?;
    guard.workspace = cloned.clone();
    Ok(Json(json!({ "path": cloned.display().to_string() })))
}

async fn list_repo_hosts(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.list_repo_hosts()?)))
}

async fn list_repo_pulls(State(state): State<AppState>) -> ApiResult<Value> {
    list_repo_activity(state, true).await
}

async fn list_repo_issues(State(state): State<AppState>) -> ApiResult<Value> {
    list_repo_activity(state, false).await
}

async fn list_repo_activity(state: AppState, pulls: bool) -> ApiResult<Value> {
    let hosts = fresh_repo_hosts(&state).await?;
    if hosts.is_empty() {
        return Ok(Json(json!({ "configured": false, "items": [] })));
    }
    let mut items = Vec::new();
    let mut errors = Vec::new();
    for host in hosts {
        let result = if pulls {
            repos::list_pulls(&host).await
        } else {
            repos::list_issues(&host).await
        };
        match result {
            Ok(found) => items.extend(found),
            Err(err) => errors.push(format!("{}: {err}", host.name)),
        }
    }
    Ok(Json(
        json!({ "configured": true, "items": items, "errors": errors }),
    ))
}

async fn provider_usage(State(state): State<AppState>) -> ApiResult<Value> {
    let (rows, auths) = {
        let guard = state.inner.lock();
        (
            guard.store.list_provider_usage()?,
            guard.store.enabled_provider_auth()?,
        )
    };
    let mut remote = std::collections::HashMap::new();
    for auth in auths {
        if let Some(found) = providers::remote_usage(&auth).await {
            remote.insert(auth.id, found);
        }
    }
    let total_tokens: i64 = rows.iter().map(|(_, tokens, _, _)| *tokens).sum();
    let items: Vec<Value> = rows
        .into_iter()
        .map(|(provider, tokens, limit, remaining)| {
            let percent = if let Some((used, quota)) = remote.get(&provider.id) {
                ((*used as f64 / *quota as f64) * 100.0)
                    .round()
                    .clamp(0.0, 100.0) as i64
            } else if let (Some(limit), Some(remaining)) = (limit, remaining) {
                if limit > 0 {
                    (((limit - remaining).max(0) as f64 / limit as f64) * 100.0).round() as i64
                } else {
                    0
                }
            } else if total_tokens > 0 {
                ((tokens as f64 / total_tokens as f64) * 100.0).round() as i64
            } else {
                0
            };
            json!({
                "id": provider.id,
                "kind": provider.kind,
                "name": provider.name,
                "tokens": tokens,
                "percent": percent,
            })
        })
        .collect();
    Ok(Json(json!(items)))
}

#[derive(Deserialize)]
struct RepoHostBody {
    kind: String,
    token: String,
    base_url: Option<String>,
    name: Option<String>,
}

async fn connect_repo_host(
    State(state): State<AppState>,
    Json(body): Json<RepoHostBody>,
) -> ApiResult<Value> {
    let kind = body.kind.trim().to_string();
    let token = body.token.trim().to_string();
    if token.is_empty() {
        return Err(EngineError::msg("informe o token da conexão").into());
    }
    let base_url = body
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| repos::default_base(&kind))
        .trim_end_matches('/')
        .to_string();
    if base_url.is_empty() {
        return Err(EngineError::msg("informe a URL do serviço").into());
    }
    let account = repos::verify(&kind, &base_url, &token).await?;
    let name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(kind.as_str())
        .to_string();
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.save_repo_host(
        &kind, &name, &base_url, &token, &account
    )?)))
}

#[derive(Deserialize)]
struct RepoOAuthStart {
    kind: String,
    base_url: Option<String>,
    name: Option<String>,
}

async fn start_repo_oauth(
    State(state): State<AppState>,
    Json(body): Json<RepoOAuthStart>,
) -> ApiResult<Value> {
    let kind = body.kind.trim().to_string();
    if !matches!(kind.as_str(), "github" | "gitlab" | "bitbucket" | "azure") {
        return Err(EngineError::msg("tipo de repositório não suportado").into());
    }
    let base_url = body
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| repos::default_base(&kind))
        .trim_end_matches('/')
        .to_string();
    if kind == "azure" && (base_url.is_empty() || base_url == "https://dev.azure.com") {
        return Err(EngineError::msg("informe a organização").into());
    }
    if base_url.is_empty() {
        return Err(EngineError::msg("informe a URL do serviço").into());
    }
    let name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(kind.as_str())
        .to_string();
    let oauth_base = state.inner.lock().oauth_base.clone();
    let session_id = {
        let mut session = oauth::new_session(&kind, &name, &base_url, String::new());
        session.authorize_url = if kind == "github" {
            oauth::github_begin_url(&oauth_base, &session.id)
        } else {
            provider_login_url(&kind, &base_url)
        };
        let id = session.id.clone();
        state.inner.lock().oauth.insert(id.clone(), session);
        id
    };
    let authorize_url = state
        .inner
        .lock()
        .oauth
        .get(&session_id)
        .map(|session| session.authorize_url.clone())
        .unwrap_or_default();
    oauth::open_browser(&authorize_url)?;
    if kind != "github" {
        oauth::spawn_credential_login(state.clone(), session_id.clone());
    }
    let guard = state.inner.lock();
    let session = guard
        .oauth
        .get(&session_id)
        .ok_or_else(|| EngineError::msg("autorização cancelada"))?;
    Ok(Json(oauth::session_json(session)))
}

async fn repo_oauth_status(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    let session = guard
        .oauth
        .get(&id)
        .ok_or_else(|| EngineError::msg("autorização cancelada"))?;
    Ok(Json(oauth::session_json(session)))
}

async fn open_repo_oauth(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Value> {
    let url = {
        let guard = state.inner.lock();
        guard
            .oauth
            .get(&id)
            .map(|session| session.authorize_url.clone())
            .ok_or_else(|| EngineError::msg("autorização cancelada"))?
    };
    oauth::open_browser(&url)?;
    Ok(Json(json!({ "ok": true })))
}

fn provider_login_url(kind: &str, base_url: &str) -> String {
    match kind {
        "gitlab" => format!("{}/users/sign_in", base_url.trim_end_matches('/')),
        "bitbucket" => "https://bitbucket.org/account/signin/".into(),
        "azure" => format!("{}/", base_url.trim_end_matches('/')),
        _ => "https://github.com/login".into(),
    }
}

async fn fresh_repo_host(
    state: &AppState,
    id: &str,
) -> std::result::Result<stillk_engine::store::RepoHostAuth, ApiError> {
    let (mut host, app) = {
        let guard = state.inner.lock();
        (
            guard.store.repo_host_auth(id)?,
            guard.store.repo_oauth_app("github")?,
        )
    };
    let store_state = state.clone();
    oauth::refresh_host_if_needed(
        move |host_id, token, refresh, expires| {
            store_state
                .inner
                .lock()
                .store
                .save_repo_host_tokens(host_id, token, refresh, expires)
        },
        app,
        &mut host,
    )
    .await?;
    Ok(host)
}

async fn fresh_repo_hosts(
    state: &AppState,
) -> std::result::Result<Vec<stillk_engine::store::RepoHostAuth>, ApiError> {
    let ids = {
        let guard = state.inner.lock();
        guard
            .store
            .list_repo_host_auth()?
            .into_iter()
            .map(|host| host.id)
            .collect::<Vec<_>>()
    };
    let mut hosts = Vec::new();
    for id in ids {
        hosts.push(fresh_repo_host(state, &id).await?);
    }
    Ok(hosts)
}

async fn list_host_repos(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Value> {
    let host = fresh_repo_host(&state, &id).await?;
    Ok(Json(json!(repos::list_repos(&host).await?)))
}

async fn delete_repo_host(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    guard.store.delete_repo_host(&id)?;
    Ok(Json(json!({ "ok": true })))
}

fn clone_repo(data_dir: &Path, url: &str, public_url: &str) -> stillk_engine::Result<PathBuf> {
    let name = repo_name(public_url);
    let dest = data_dir.join("repos").join(&name);
    if dest.exists() {
        return Ok(dest.canonicalize().unwrap_or(dest));
    }
    std::fs::create_dir_all(data_dir.join("repos"))?;
    let output = std::process::Command::new("git")
        .args(["clone", "--", url, dest.to_string_lossy().as_ref()])
        .output()
        .map_err(|err| EngineError::msg(format!("git indisponível: {err}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let safe = stderr.replace(url, "[repo]").replace(public_url, "[repo]");
        return Err(EngineError::msg(if safe.trim().is_empty() {
            "não foi possível conectar o repositório".into()
        } else {
            safe.trim().to_string()
        }));
    }
    let _ = std::process::Command::new("git")
        .args([
            "-C",
            dest.to_string_lossy().as_ref(),
            "remote",
            "set-url",
            "origin",
            public_url,
        ])
        .output();
    Ok(dest.canonicalize().unwrap_or(dest))
}

fn repo_name(url: &str) -> String {
    let trimmed = url.trim_end_matches('/').trim_end_matches(".git");
    let raw = trimmed.rsplit(['/', '\\', ':']).next().unwrap_or("repo");
    let slug: String = raw
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '-'
            }
        })
        .collect();
    if slug.is_empty() {
        "repo".into()
    } else {
        slug
    }
}

async fn list_projects(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.list_projects()?)))
}

async fn create_project(
    State(state): State<AppState>,
    Json(body): Json<CreateProject>,
) -> ApiResult<Value> {
    let mut guard = state.inner.lock();
    let project = projects::create(&guard.data_dir, &guard.store, &body)?;
    guard.workspace = PathBuf::from(&project.path);
    Ok(Json(json!(project)))
}

#[derive(Deserialize)]
struct PathQuery {
    path: Option<String>,
    column: Option<String>,
}

async fn list_files(
    State(state): State<AppState>,
    Query(query): Query<PathQuery>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(files::tree(
        &guard.workspace,
        query.path.as_deref().unwrap_or(""),
        6
    )?)))
}

async fn read_file(
    State(state): State<AppState>,
    Query(query): Query<PathQuery>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    let path = query.path.unwrap_or_default();
    Ok(Json(json!(files::read_for_editor(
        &guard.workspace,
        &path
    )?)))
}

#[derive(Deserialize)]
struct WriteFile {
    path: String,
    content: String,
}

async fn write_file(
    State(state): State<AppState>,
    Json(body): Json<WriteFile>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    files::write_text(&guard.workspace, &body.path, &body.content)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct CreateFile {
    path: String,
    kind: String,
}

async fn create_file(
    State(state): State<AppState>,
    Json(body): Json<CreateFile>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    files::create_entry(&guard.workspace, &body.path, &body.kind)?;
    Ok(Json(json!({ "ok": true })))
}

async fn delete_file(
    State(state): State<AppState>,
    Json(body): Json<PathQuery>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    files::delete_entry(&guard.workspace, body.path.as_deref().unwrap_or(""))?;
    Ok(Json(json!({ "ok": true })))
}

async fn git_status(State(state): State<AppState>) -> Json<Value> {
    let guard = state.inner.lock();
    Json(json!(git::status(&guard.workspace)))
}

async fn git_diff(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    let changes = git::changes(&guard.workspace);
    let diff = changes
        .iter()
        .map(|change| change.patch.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Json(json!({ "diff": diff, "files": changes })))
}

async fn git_log(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(
        git::log(&guard.workspace, 20).unwrap_or_default()
    )))
}

#[derive(Deserialize)]
struct CommitBody {
    message: String,
}

async fn git_commit(
    State(state): State<AppState>,
    Json(body): Json<CommitBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    git::commit(&guard.workspace, &body.message)?;
    Ok(Json(json!(git::status(&guard.workspace))))
}

async fn git_push(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    let output = git::push(&guard.workspace)?;
    Ok(Json(
        json!({ "ok": true, "output": output, "status": git::status(&guard.workspace) }),
    ))
}

async fn venv_info(State(state): State<AppState>) -> Json<Value> {
    let guard = state.inner.lock();
    Json(json!(venv::info(&guard.workspace)))
}

async fn venv_create(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(venv::create(&guard.workspace)?)))
}

#[derive(Deserialize)]
struct InstallBody {
    packages: Vec<String>,
}

async fn venv_install(
    State(state): State<AppState>,
    Json(body): Json<InstallBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(venv::install(
        &guard.workspace,
        &body.packages
    )?)))
}

async fn list_notebooks(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(notebook::list(&guard.workspace)?)))
}

async fn load_notebook(
    State(state): State<AppState>,
    Query(query): Query<PathQuery>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(notebook::load(
        &guard.workspace,
        query.path.as_deref().unwrap_or("")
    )?)))
}

#[derive(Deserialize)]
struct RunNotebook {
    path: String,
    index: Option<usize>,
}

async fn run_notebook(
    State(state): State<AppState>,
    Json(body): Json<RunNotebook>,
) -> ApiResult<Value> {
    let workspace = state.inner.lock().workspace.clone();
    let result = tokio::task::spawn_blocking(move || {
        if let Some(index) = body.index {
            notebook::run_cell(&workspace, &body.path, index).map(|value| json!(value))
        } else {
            notebook::run_all(&workspace, &body.path).map(|value| json!(value))
        }
    })
    .await
    .map_err(|err| EngineError::msg(err.to_string()))??;
    Ok(Json(result))
}

async fn list_datasets(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(dataset::list_datasets(&guard.workspace)?)))
}

async fn preview_dataset(
    State(state): State<AppState>,
    Query(query): Query<PathQuery>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(dataset::preview(
        &guard.workspace,
        query.path.as_deref().unwrap_or("")
    )?)))
}

async fn profile_dataset(
    State(state): State<AppState>,
    Query(query): Query<PathQuery>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(dataset::profile(
        &guard.workspace,
        query.path.as_deref().unwrap_or("")
    )?)))
}

async fn corr_dataset(
    State(state): State<AppState>,
    Query(query): Query<PathQuery>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(dataset::correlation(
        &guard.workspace,
        query.path.as_deref().unwrap_or("")
    )?)))
}

async fn dist_dataset(
    State(state): State<AppState>,
    Query(query): Query<PathQuery>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(dataset::distribution(
        &guard.workspace,
        query.path.as_deref().unwrap_or(""),
        query.column.as_deref().unwrap_or("")
    )?)))
}

async fn outlier_dataset(
    State(state): State<AppState>,
    Query(query): Query<PathQuery>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(dataset::outliers(
        &guard.workspace,
        query.path.as_deref().unwrap_or(""),
        query.column.as_deref()
    )?)))
}

async fn list_sql(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    let connections = guard.store.list_connections()?;
    let safe: Vec<Value> = connections
        .into_iter()
        .map(
            |c| json!({"id": c.id, "name": c.name, "engine": c.engine, "created_at": c.created_at}),
        )
        .collect();
    Ok(Json(json!(safe)))
}

#[derive(Deserialize)]
struct SaveSql {
    name: String,
    engine: String,
    url: String,
}

async fn save_sql(State(state): State<AppState>, Json(body): Json<SaveSql>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    let saved = guard
        .store
        .save_connection(&body.name, &body.engine, &body.url)?;
    Ok(Json(
        json!({"id": saved.id, "name": saved.name, "engine": saved.engine}),
    ))
}

#[derive(Deserialize)]
struct RunSql {
    engine: Option<String>,
    url: Option<String>,
    connection_id: Option<String>,
    query: String,
}

async fn run_sql(State(state): State<AppState>, Json(body): Json<RunSql>) -> ApiResult<Value> {
    let (engine, url) = {
        let guard = state.inner.lock();
        if let Some(id) = body.connection_id {
            let conn = guard.store.get_connection(&id)?;
            (conn.engine, conn.url)
        } else {
            (
                body.engine.unwrap_or_else(|| "postgres".into()),
                body.url.unwrap_or_default(),
            )
        }
    };
    Ok(Json(json!(
        sql::run_query(&engine, &url, &body.query).await?
    )))
}

async fn list_experiments(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.list_experiments()?)))
}

#[derive(Deserialize)]
struct NameBody {
    name: String,
}

async fn create_experiment(
    State(state): State<AppState>,
    Json(body): Json<NameBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard
        .store
        .create_experiment(&body.name, None)?)))
}

#[derive(Deserialize)]
struct ExperimentQuery {
    experiment_id: Option<String>,
}

async fn list_runs(
    State(state): State<AppState>,
    Query(query): Query<ExperimentQuery>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard
        .store
        .list_runs(query.experiment_id.as_deref())?)))
}

#[derive(Deserialize)]
struct StartRun {
    experiment_id: String,
    name: String,
}

async fn start_run(State(state): State<AppState>, Json(body): Json<StartRun>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard
        .store
        .start_run(&body.experiment_id, &body.name)?)))
}

async fn get_run(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.get_run(&id)?)))
}

async fn log_params(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    guard.store.get_run(&id)?;
    if let Some(map) = body.as_object() {
        for (key, value) in map {
            let text = value
                .as_str()
                .map(|s| s.to_string())
                .unwrap_or_else(|| value.to_string());
            guard.store.log_param(&id, key, &text)?;
        }
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct MetricBody {
    key: String,
    value: f64,
    step: Option<i64>,
}

async fn log_metrics(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<MetricBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    guard
        .store
        .log_metric(&id, &body.key, body.value, body.step.unwrap_or(0))?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct ArtifactBody {
    name: String,
    path: String,
    kind: Option<String>,
}

async fn log_artifact(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<ArtifactBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.log_artifact(
        &id,
        &body.name,
        &body.path,
        body.kind.as_deref().unwrap_or("file")
    )?)))
}

#[derive(Deserialize)]
struct FinishBody {
    status: Option<String>,
    notes: Option<String>,
}

async fn finish_run(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<FinishBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    guard.store.finish_run(
        &id,
        body.status.as_deref().unwrap_or("completed"),
        body.notes.as_deref(),
    )?;
    Ok(Json(json!(guard.store.get_run(&id)?)))
}

#[derive(Deserialize)]
struct CompareBody {
    ids: Vec<String>,
}

async fn compare_runs(
    State(state): State<AppState>,
    Json(body): Json<CompareBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    let runs = body
        .ids
        .iter()
        .map(|id| guard.store.get_run(id))
        .collect::<stillk_engine::Result<Vec<_>>>()?;
    Ok(Json(json!(runs)))
}

async fn list_models(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.list_models()?)))
}

#[derive(Deserialize)]
struct CreateModel {
    name: String,
    task: String,
}

async fn create_model(
    State(state): State<AppState>,
    Json(body): Json<CreateModel>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard
        .store
        .create_model(&body.name, &body.task)?)))
}

async fn get_model(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.get_model(&id)?)))
}

#[derive(Deserialize)]
struct VersionBody {
    run_id: Option<String>,
    metrics: Option<Value>,
    artifact_path: String,
    notes: Option<String>,
}

async fn register_version(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<VersionBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    stillk_engine::paths::resolve_under(&guard.workspace, &body.artifact_path)?;
    Ok(Json(json!(guard.store.register_version(
        &id,
        body.run_id.as_deref(),
        &body.metrics.unwrap_or(json!({})),
        &body.artifact_path,
        body.notes.as_deref()
    )?)))
}

#[derive(Deserialize)]
struct StageBody {
    stage: String,
}

async fn set_stage(
    State(state): State<AppState>,
    AxumPath((id, version)): AxumPath<(String, i64)>,
    Json(body): Json<StageBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    guard.store.set_stage(&id, version, &body.stage)?;
    Ok(Json(json!(guard.store.get_model(&id)?)))
}

#[derive(Deserialize)]
struct ExportBody {
    dest: String,
}

async fn export_version(
    State(state): State<AppState>,
    AxumPath((id, version)): AxumPath<(String, i64)>,
    Json(body): Json<ExportBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    let model = guard.store.get_model(&id)?;
    let found = model
        .versions
        .iter()
        .find(|v| v.version == version)
        .ok_or_else(|| EngineError::msg("versão não encontrada"))?;
    let path = runtime::export_model(&guard.workspace, &found.artifact_path, &body.dest)?;
    Ok(Json(json!({ "path": path })))
}

async fn model_history(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.model_history(&id)?)))
}

async fn list_pipelines(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.list_pipelines()?)))
}

#[derive(Deserialize)]
struct PipelineBody {
    name: String,
    definition: Value,
    schedule: Option<String>,
}

async fn save_pipeline(
    State(state): State<AppState>,
    Json(body): Json<PipelineBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.save_pipeline(
        &body.name,
        &body.definition,
        body.schedule.as_deref()
    )?)))
}

async fn run_pipeline(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Value> {
    let (workspace, run_id, steps) = {
        let guard = state.inner.lock();
        let (run_id, steps) = runtime::begin_pipeline(&guard.store, &id)?;
        (guard.workspace.clone(), run_id, steps)
    };
    let (ok, log) =
        tokio::task::spawn_blocking(move || runtime::execute_pipeline_steps(&workspace, &steps))
            .await
            .map_err(|err| EngineError::msg(err.to_string()))?;
    state.inner.lock().store.finish_pipeline_run(
        &run_id,
        if ok { "completed" } else { "failed" },
        &log,
    )?;
    Ok(Json(json!({ "log": log })))
}

async fn list_pipeline_runs(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.list_pipeline_runs(None)?)))
}

async fn list_deployments(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.list_deployments()?)))
}

#[derive(Deserialize)]
struct DeployBody {
    model_id: String,
    version: i64,
    name: String,
}

async fn create_deployment(
    State(state): State<AppState>,
    Json(body): Json<DeployBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    let deployment =
        guard
            .store
            .create_deployment(&body.model_id, body.version, &body.name, "/api/infer")?;
    let endpoint = format!("/api/infer/{}", deployment.id);
    Ok(Json(json!({
        "id": deployment.id,
        "endpoint": endpoint,
        "status": deployment.status
    })))
}

async fn infer(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    let deployment = guard.store.get_deployment(&id)?;
    let model = guard.store.get_model(&deployment.model_id)?;
    let version = model
        .versions
        .iter()
        .find(|v| v.version == deployment.version)
        .ok_or_else(|| EngineError::msg("versão do deploy não encontrada"))?;
    let path = stillk_engine::paths::resolve_under(&guard.workspace, &version.artifact_path)?;
    let linear = runtime::load_linear_model(&path)?;
    Ok(Json(runtime::predict(&linear, &body)?))
}

#[derive(Deserialize)]
struct DriftBody {
    deployment_id: Option<String>,
    baseline: String,
    current: String,
}

async fn check_drift(
    State(state): State<AppState>,
    Json(body): Json<DriftBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    if let Some(deployment_id) = body.deployment_id.as_deref() {
        guard.store.get_deployment(deployment_id)?;
    }
    let detail = runtime::check_drift(&guard.workspace, &body.baseline, &body.current)?;
    if let Some(deployment_id) = body.deployment_id {
        let score = detail.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0);
        guard.store.save_drift(&deployment_id, score, &detail)?;
    }
    Ok(Json(detail))
}

async fn list_drift(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.list_drift(None)?)))
}

async fn copilot_analyze(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(copilot::analyze_project(&guard.workspace)?)))
}

#[derive(Deserialize)]
struct AskBody {
    question: String,
}

async fn copilot_ask(State(state): State<AppState>, Json(body): Json<AskBody>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(copilot::ask(&guard.workspace, &body.question)?)))
}

async fn list_chats(State(state): State<AppState>) -> ApiResult<Value> {
    let mut chats = state.inner.lock().store.list_chats()?;
    // Chats created before branch tracking show the branch their next message will use.
    let mut branches = std::collections::HashMap::new();
    for chat in chats.iter_mut().filter(|chat| chat.branch.is_none()) {
        if let Some(path) = &chat.project_path {
            chat.branch = branches
                .entry(path.clone())
                .or_insert_with(|| git::head_branch(std::path::Path::new(path)))
                .clone();
        }
    }
    Ok(Json(json!(chats)))
}

#[derive(Deserialize)]
struct CreateChat {
    title: Option<String>,
    mode: Option<String>,
    model: Option<String>,
}

fn default_chat_model(store: &Store) -> Result<String, EngineError> {
    let providers = store.list_providers()?;
    Ok(providers
        .iter()
        .find(|item| {
            item.active
                && providers::provider_ready(&item.kind, &item.base_url, item.has_key, item.enabled)
        })
        .or_else(|| {
            providers.iter().find(|item| {
                providers::provider_ready(&item.kind, &item.base_url, item.has_key, item.enabled)
            })
        })
        .map(|item| item.name.clone())
        .unwrap_or_else(|| "Connect a provider".into()))
}

fn resolve_chat_provider(store: &Store, model: &str) -> Result<Option<ProviderAuth>, EngineError> {
    if let Some(provider) = store.provider_by_name(model)? {
        return Ok(Some(provider));
    }
    let fallback = default_chat_model(store)?;
    if fallback == "Conecte um provedor" || fallback == "Connect a provider" {
        return Ok(None);
    }
    store.provider_by_name(&fallback)
}

fn current_branch(workspace: &std::path::Path) -> Option<String> {
    let status = git::status(workspace);
    if status.available {
        Some(status.branch)
    } else {
        None
    }
}

async fn create_chat(
    State(state): State<AppState>,
    Json(body): Json<CreateChat>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    if guard.workspace.is_dir() {
        let _ = projects::open_existing(&guard.store, &guard.workspace);
    }
    let requested = body.model.as_deref().unwrap_or("");
    let model = if requested.is_empty()
        || requested == "Stillk Copilot"
        || requested == "Conecte um provedor"
        || requested == "Connect a provider"
    {
        default_chat_model(&guard.store)?
    } else {
        requested.to_string()
    };
    let chat = guard.store.create_chat(
        body.title.as_deref().unwrap_or("New chat"),
        body.mode.as_deref().unwrap_or("project"),
        &model,
        Some(&stillk_engine::paths::display_path(&guard.workspace)),
        current_branch(&guard.workspace).as_deref(),
    )?;
    Ok(Json(json!(chat)))
}

async fn get_chat(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    let chat = guard.store.get_chat(&id)?;
    let messages = guard.store.list_messages(&id)?;
    Ok(Json(json!({ "chat": chat, "messages": messages })))
}

#[derive(Deserialize)]
struct ChatMessageBody {
    text: String,
}

async fn post_chat_message(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<ChatMessageBody>,
) -> ApiResult<Value> {
    let text = body.text.trim().to_string();
    if text.is_empty() {
        return Err(EngineError::msg("mensagem vazia").into());
    }
    let (provider, history, workspace) = {
        let guard = state.inner.lock();
        let chat = guard.store.get_chat(&id)?;
        let provider = resolve_chat_provider(&guard.store, &chat.model)?;
        let Some(provider) = provider else {
            return Err(EngineError::msg("Connect a provider").into());
        };
        if !provider_auth_ready(&guard.store, &provider)? {
            return Err(EngineError::msg("Connect a provider").into());
        }
        let history = guard
            .store
            .list_messages(&id)?
            .into_iter()
            .map(|message| (message.role, message.text))
            .collect::<Vec<_>>();
        guard.store.add_message(&id, "user", &text)?;
        if let Some(branch) = current_branch(&guard.workspace) {
            let _ = guard.store.set_chat_branch(&id, &branch);
        }
        (provider, history, guard.workspace.clone())
    };
    let context = agents::project_context(&workspace);
    let messages = agents::chat_messages(&context, &history, &text);
    let completion = providers::complete(&provider, &messages).await?;
    let edits = agents::parse_file_edits(&completion.text).unwrap_or_default();
    let written = if edits.is_empty() {
        Vec::new()
    } else {
        agents::apply_file_edits(&workspace, &edits)?
    };
    let answer = agents::visible_reply(&completion.text, &written);
    let guard = state.inner.lock();
    let _ = guard.store.record_provider_usage(
        &provider.id,
        completion.tokens,
        completion.limit,
        completion.remaining,
    );
    let assistant = guard.store.add_message(&id, "assistant", &answer)?;
    let chat = guard.store.get_chat(&id)?;
    let messages = guard.store.list_messages(&id)?;
    Ok(Json(
        json!({ "chat": chat, "message": assistant, "messages": messages, "files": written }),
    ))
}

fn provider_auth_ready(
    store: &stillk_engine::Store,
    provider: &ProviderAuth,
) -> Result<bool, EngineError> {
    let listed = store.list_providers()?;
    Ok(listed.iter().any(|item| {
        item.id == provider.id
            && providers::provider_ready(&item.kind, &item.base_url, item.has_key, item.enabled)
    }))
}

async fn list_agents(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    let path = stillk_engine::paths::display_path(&guard.workspace);
    Ok(Json(json!(guard.store.list_agents(&path)?)))
}

async fn get_agent(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.get_agent(&id)?)))
}

#[derive(Deserialize)]
struct StartAgentsBody {
    tasks: Vec<String>,
    provider: Option<String>,
}

async fn start_agents(
    State(state): State<AppState>,
    Json(body): Json<StartAgentsBody>,
) -> ApiResult<Value> {
    let tasks: Vec<String> = body
        .tasks
        .into_iter()
        .map(|task| task.trim().to_string())
        .filter(|task| !task.is_empty())
        .take(8)
        .collect();
    if tasks.is_empty() {
        return Err(EngineError::msg("informe ao menos uma feature").into());
    }
    let (provider, workspace, project_path, started) = {
        let guard = state.inner.lock();
        if !guard.workspace.is_dir() {
            return Err(EngineError::msg("Open a file, a folder, or connect a repository.").into());
        }
        let model = body.provider.as_deref().unwrap_or("");
        let provider = resolve_chat_provider(&guard.store, model)?;
        let Some(provider) = provider else {
            return Err(EngineError::msg("Connect a provider").into());
        };
        if !provider_auth_ready(&guard.store, &provider)? {
            return Err(EngineError::msg("Connect a provider").into());
        }
        let project_path = stillk_engine::paths::display_path(&guard.workspace);
        let mut started = Vec::new();
        for task in &tasks {
            let title: String = task.chars().take(48).collect();
            started.push(
                guard
                    .store
                    .create_agent(&project_path, &title, task, &provider.name)?,
            );
        }
        (provider, guard.workspace.clone(), project_path, started)
    };

    for agent in &started {
        let state = state.clone();
        let provider = provider.clone();
        let workspace = workspace.clone();
        let project_path = project_path.clone();
        let agent_id = agent.id.clone();
        let task = agent.task.clone();
        tokio::spawn(async move {
            let context = agents::project_context(&workspace);
            let messages = agents::agent_messages(&context, &task);
            let outcome = providers::complete(&provider, &messages).await;
            let guard = state.inner.lock();
            match outcome {
                Ok(completion) => {
                    let _ = guard.store.record_provider_usage(
                        &provider.id,
                        completion.tokens,
                        completion.limit,
                        completion.remaining,
                    );
                    match agents::parse_file_edits(&completion.text).and_then(|edits| {
                        let written = agents::apply_file_edits(Path::new(&project_path), &edits)?;
                        Ok(written)
                    }) {
                        Ok(written) => {
                            let reply = agents::visible_reply(&completion.text, &written);
                            let _ = guard
                                .store
                                .finish_agent(&agent_id, "done", &reply, &written, "");
                        }
                        Err(error) => {
                            let _ = guard.store.finish_agent(
                                &agent_id,
                                "error",
                                &completion.text,
                                &[],
                                &error.to_string(),
                            );
                        }
                    }
                }
                Err(error) => {
                    let _ =
                        guard
                            .store
                            .finish_agent(&agent_id, "error", "", &[], &error.to_string());
                }
            }
        });
    }

    Ok(Json(json!({ "agents": started })))
}

#[derive(Deserialize)]
struct ChatModelBody {
    model: String,
}

async fn set_chat_model(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<ChatModelBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    if guard.store.provider_by_name(&body.model)?.is_none() {
        return Err(EngineError::msg("Connect a provider").into());
    }
    Ok(Json(json!(guard.store.set_chat_model(&id, &body.model)?)))
}

#[derive(Deserialize)]
struct ChatBranchBody {
    branch: String,
}

async fn set_chat_branch(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<ChatBranchBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    guard.store.set_chat_branch(&id, body.branch.trim())?;
    Ok(Json(json!(guard.store.get_chat(&id)?)))
}

#[derive(Deserialize)]
struct FinishAgentBody {
    status: Option<String>,
    result: Option<String>,
    files: Option<Vec<String>>,
    error: Option<String>,
}

async fn finish_agent(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<FinishAgentBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    let status = body.status.as_deref().unwrap_or("done");
    let result = body.result.as_deref().unwrap_or("");
    let files = body.files.unwrap_or_default();
    let error = body.error.as_deref().unwrap_or("");
    Ok(Json(json!(guard
        .store
        .finish_agent(&id, status, result, &files, error)?)))
}

async fn list_channels(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.list_channels()?)))
}

#[derive(Deserialize)]
struct ChannelBody {
    kind: String,
    name: String,
    detail: Option<String>,
}

async fn connect_channel(
    State(state): State<AppState>,
    Json(body): Json<ChannelBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    let channel = guard.store.connect_channel(
        &body.kind,
        &body.name,
        body.detail.as_deref().unwrap_or(""),
    )?;
    Ok(Json(json!(channel)))
}

async fn provider_catalog() -> Json<Value> {
    Json(providers::catalog())
}

async fn list_providers(State(state): State<AppState>) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.list_providers()?)))
}

#[derive(Deserialize)]
struct ProviderBody {
    kind: String,
    name: String,
    base_url: String,
    api_key: Option<String>,
    model: String,
    protocol: Option<String>,
}

async fn save_provider(
    State(state): State<AppState>,
    Json(body): Json<ProviderBody>,
) -> ApiResult<Value> {
    let name = body.name.trim();
    let base_url = body.base_url.trim();
    let model = body.model.trim();
    if name.is_empty() || base_url.is_empty() || model.is_empty() {
        return Err(EngineError::msg("informe nome, URL e modelo do provider").into());
    }
    let protocol = body.protocol.as_deref().unwrap_or("openai").trim();
    if protocol != "openai" && protocol != "anthropic" {
        return Err(EngineError::msg("protocolo deve ser openai ou anthropic").into());
    }
    let guard = state.inner.lock();
    let saved = guard.store.save_provider(
        body.kind.trim(),
        name,
        base_url,
        body.api_key.as_deref().unwrap_or("").trim(),
        model,
        protocol,
    )?;
    Ok(Json(json!(saved)))
}

async fn activate_provider(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard.store.activate_provider(&id)?)))
}

async fn delete_provider(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    guard.store.delete_provider(&id)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct ProviderEnabledBody {
    enabled: bool,
}

async fn set_provider_enabled(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<ProviderEnabledBody>,
) -> ApiResult<Value> {
    let guard = state.inner.lock();
    Ok(Json(json!(guard
        .store
        .set_provider_enabled(&id, body.enabled)?)))
}

async fn check_provider(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Value> {
    let provider = {
        let guard = state.inner.lock();
        guard.store.provider_auth(&id)?
    };
    let status = providers::check(&provider).await?;
    Ok(Json(json!({ "id": provider.id, "status": status })))
}

async fn train_sample(State(state): State<AppState>) -> ApiResult<Value> {
    let (workspace, python, base_url) = {
        let guard = state.inner.lock();
        (
            guard.workspace.clone(),
            venv::resolve_python(&guard.workspace),
            guard.base_url.clone(),
        )
    };
    let output = tokio::task::spawn_blocking(move || {
        std::process::Command::new(python)
            .arg("train.py")
            .current_dir(&workspace)
            .env("STILLK_URL", base_url)
            .output()
    })
    .await
    .map_err(|err| EngineError::msg(err.to_string()))?
    .map_err(|err| EngineError::msg(err.to_string()))?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if !output.status.success() {
        return Err(EngineError::msg(format!("{stdout}\n{stderr}")).into());
    }
    Ok(Json(json!({ "stdout": stdout, "stderr": stderr })))
}

async fn terminal_ws(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    let cwd = state.inner.lock().workspace.clone();
    ws.on_upgrade(move |socket| terminal::handle(socket, cwd))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_resources_map_to_not_found() {
        assert_eq!(
            api_status(&EngineError::msg("run não encontrado")),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            api_status(&EngineError::msg("arquivo não encontrado")),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            api_status(&EngineError::msg("célula inexistente")),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            api_status(&EngineError::msg("agente não encontrado")),
            StatusCode::NOT_FOUND
        );
        let missing = std::io::Error::new(std::io::ErrorKind::NotFound, "gone");
        assert_eq!(
            api_status(&EngineError::from(missing)),
            StatusCode::NOT_FOUND
        );
    }

    #[test]
    fn other_api_errors_stay_bad_request() {
        assert_eq!(
            api_status(&EngineError::msg("caminho fora do workspace")),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            api_status(&EngineError::msg("mensagem vazia")),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            api_status(&EngineError::msg("já existe")),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            api_status(&EngineError::msg("estágio inválido")),
            StatusCode::BAD_REQUEST
        );
    }
}
