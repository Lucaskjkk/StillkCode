use std::path::PathBuf;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use stillk_engine::Store;
use stillk_server::{bind, ServerConfig};
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;

static HOME_LOCK: Mutex<()> = Mutex::const_new(());

struct TestServer {
    addr: std::net::SocketAddr,
    home: PathBuf,
    workspace: PathBuf,
    task: JoinHandle<()>,
    _guard: tokio::sync::MutexGuard<'static, ()>,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_dir_all(&self.home);
        if self.workspace != sample_workspace() {
            let _ = std::fs::remove_dir_all(&self.workspace);
        }
    }
}

fn sample_workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples/iris-classifier")
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), dest).unwrap();
        }
    }
}

fn copy_sample_workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "stillk-http-workspace-{}-{}-{name}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(&sample_workspace(), &dir);
    dir
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .expect("http client")
}

async fn boot() -> TestServer {
    boot_with(sample_workspace()).await
}

async fn boot_with(workspace: PathBuf) -> TestServer {
    let guard = HOME_LOCK.lock().await;
    let home = std::env::temp_dir().join(format!(
        "stillk-http-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("STILLK_HOME", &home);

    let bound = bind(ServerConfig {
        host: "127.0.0.1".into(),
        port: 0,
        workspace: Some(workspace.clone()),
        web: None,
    })
    .await
    .expect("bind test server");
    let addr = bound.addr();
    let task = tokio::spawn(async move {
        let _ = bound.run().await;
    });

    let client = client();
    let health = format!("http://{addr}/api/health");
    for _ in 0..50 {
        if client
            .get(&health)
            .send()
            .await
            .map(|response| response.status().is_success())
            .unwrap_or(false)
        {
            return TestServer {
                addr,
                home,
                workspace,
                task,
                _guard: guard,
            };
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    task.abort();
    panic!("test server did not become ready");
}

async fn get_json(addr: std::net::SocketAddr, path: &str) -> (reqwest::StatusCode, Value) {
    let response = client()
        .get(format!("http://{addr}{path}"))
        .send()
        .await
        .expect("request");
    let status = response.status();
    let body = response.json::<Value>().await.unwrap_or(Value::Null);
    (status, body)
}

async fn post_json(
    addr: std::net::SocketAddr,
    path: &str,
    payload: Value,
    timeout: Duration,
) -> (reqwest::StatusCode, Value) {
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .expect("http client");
    let response = client
        .post(format!("http://{addr}{path}"))
        .json(&payload)
        .send()
        .await
        .expect("request");
    let status = response.status();
    let body = response.json::<Value>().await.unwrap_or(Value::Null);
    (status, body)
}

async fn collect_until(
    socket: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    output: &mut String,
    needle: &str,
    timeout: Duration,
) {
    let deadline = tokio::time::Instant::now() + timeout;
    while tokio::time::Instant::now() < deadline && !output.contains(needle) {
        match tokio::time::timeout(Duration::from_millis(400), socket.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                output.push_str(&text);
                if text.contains("\u{1b}[6n") {
                    let _ = socket.send(Message::Text("\u{1b}[1;1R".into())).await;
                }
            }
            Ok(Some(Ok(Message::Binary(bytes)))) => {
                output.push_str(&String::from_utf8_lossy(&bytes))
            }
            Ok(Some(Ok(Message::Close(_)))) | Ok(None) => break,
            _ => {}
        }
    }
}

#[tokio::test]
async fn missing_resources_return_404_bodies() {
    let server = boot().await;
    let cases = [
        "/api/runs/missing-run",
        "/api/files/read?path=missing.txt",
        "/api/models/missing-model",
        "/api/chats/missing-chat",
        "/api/agents/missing-agent",
        "/api/notebooks/load?path=notebooks/missing.ipynb",
        "/api/datasets/preview?path=data/missing.csv",
        "/api/models/missing-model/history",
    ];
    for path in cases {
        let (status, body) = get_json(server.addr, path).await;
        assert_eq!(status, reqwest::StatusCode::NOT_FOUND, "{path}");
        let error = body.get("error").and_then(Value::as_str).unwrap_or("");
        assert!(
            error.contains("não encontrado")
                || error.contains("não encontrada")
                || error.contains("inexistente"),
            "{path} body: {body}"
        );
    }

    let health = get_json(server.addr, "/api/health").await;
    assert_eq!(health.0, reqwest::StatusCode::OK);
    assert_eq!(health.1["ok"], true);

    let missing_branch = post_json(
        server.addr,
        "/api/chats/missing-chat/branch",
        serde_json::json!({ "branch": "exp" }),
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(missing_branch.0, reqwest::StatusCode::NOT_FOUND);
    assert!(missing_branch.1["error"]
        .as_str()
        .unwrap_or("")
        .contains("chat não encontrado"));

    let missing_finish = post_json(
        server.addr,
        "/api/agents/missing-agent/finish",
        serde_json::json!({ "status": "done" }),
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(missing_finish.0, reqwest::StatusCode::NOT_FOUND);
    assert!(missing_finish.1["error"]
        .as_str()
        .unwrap_or("")
        .contains("agente não encontrado"));

    let missing_params = post_json(
        server.addr,
        "/api/runs/missing-run/params",
        serde_json::json!({}),
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(missing_params.0, reqwest::StatusCode::NOT_FOUND);
    assert!(missing_params.1["error"]
        .as_str()
        .unwrap_or("")
        .contains("run não encontrado"));

    let missing_drift = post_json(
        server.addr,
        "/api/drift/check",
        serde_json::json!({
            "deployment_id": "missing-deploy",
            "baseline": "data/iris.csv",
            "current": "data/iris-current.csv"
        }),
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(missing_drift.0, reqwest::StatusCode::NOT_FOUND);
    assert!(missing_drift.1["error"]
        .as_str()
        .unwrap_or("")
        .contains("deploy não encontrado"));
}

#[tokio::test]
async fn chat_branch_and_agent_finish_round_trip_over_http() {
    let server = boot().await;

    let created = post_json(
        server.addr,
        "/api/chats",
        serde_json::json!({ "title": "branch-check" }),
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(
        created.0,
        reqwest::StatusCode::OK,
        "create chat: {}",
        created.1
    );
    let chat_id = created.1["id"].as_str().expect("chat id").to_string();

    let branched = post_json(
        server.addr,
        &format!("/api/chats/{chat_id}/branch"),
        serde_json::json!({ "branch": "exp" }),
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(
        branched.0,
        reqwest::StatusCode::OK,
        "set branch: {}",
        branched.1
    );
    assert_eq!(branched.1["branch"], "exp");

    let loaded_chat = get_json(server.addr, &format!("/api/chats/{chat_id}")).await;
    assert_eq!(loaded_chat.0, reqwest::StatusCode::OK);
    assert_eq!(loaded_chat.1["chat"]["branch"], "exp");

    let agent_id = {
        let store = Store::open(&server.home.join("stillk.db")).expect("open store");
        store
            .create_agent(
                server.workspace.to_str().expect("workspace path"),
                "baseline",
                "compare models",
                "lab",
            )
            .expect("create agent")
            .id
    };

    let finished = post_json(
        server.addr,
        &format!("/api/agents/{agent_id}/finish"),
        serde_json::json!({
            "status": "done",
            "result": "ok",
            "files": ["train.py"]
        }),
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(
        finished.0,
        reqwest::StatusCode::OK,
        "finish agent: {}",
        finished.1
    );
    assert_eq!(finished.1["status"], "done");
    assert_eq!(finished.1["result"], "ok");
    assert_eq!(finished.1["files"][0], "train.py");

    let loaded_agent = get_json(server.addr, &format!("/api/agents/{agent_id}")).await;
    assert_eq!(loaded_agent.0, reqwest::StatusCode::OK);
    assert_eq!(loaded_agent.1["status"], "done");
    assert_eq!(loaded_agent.1["result"], "ok");
}

#[tokio::test]
async fn notebook_run_and_dataset_preview_work_over_http() {
    let workspace = copy_sample_workspace("notebook-dataset");
    let server = boot_with(workspace).await;

    let preview = get_json(server.addr, "/api/datasets/preview?path=data/iris.csv").await;
    assert_eq!(preview.0, reqwest::StatusCode::OK);
    let columns = preview.1["columns"].as_array().cloned().unwrap_or_default();
    assert!(columns
        .iter()
        .any(|column| column.as_str() == Some("sepal_length")));
    assert!(preview.1["rows"]
        .as_array()
        .map(|rows| !rows.is_empty())
        .unwrap_or(false));

    let run = post_json(
        server.addr,
        "/api/notebooks/run",
        serde_json::json!({ "path": "notebooks/explore.ipynb", "index": 1 }),
        Duration::from_secs(20),
    )
    .await;
    assert_eq!(
        run.0,
        reqwest::StatusCode::OK,
        "notebook run body: {}",
        run.1
    );
    assert_eq!(run.1["ok"], true, "stderr: {}", run.1["stderr"]);
    let stdout = run.1["stdout"].as_str().unwrap_or("");
    assert!(stdout.contains("linhas 150"), "stdout: {stdout}");
    assert!(stdout.contains("petal_width"), "stdout: {stdout}");
}

#[tokio::test]
async fn model_history_includes_created_at() {
    let server = boot().await;
    let created = post_json(
        server.addr,
        "/api/models",
        serde_json::json!({ "name": "iris-logreg", "task": "classification" }),
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(
        created.0,
        reqwest::StatusCode::OK,
        "create model: {}",
        created.1
    );
    let model_id = created.1["id"].as_str().expect("model id");
    let history = get_json(server.addr, &format!("/api/models/{model_id}/history")).await;
    assert_eq!(history.0, reqwest::StatusCode::OK, "history: {}", history.1);
    let events = history.1.as_array().cloned().unwrap_or_default();
    assert!(!events.is_empty(), "history: {}", history.1);
    let created_at = events[0]["created_at"].as_str().unwrap_or("");
    assert!(
        created_at.contains('T'),
        "history event missing timestamp: {}",
        history.1
    );
}

#[tokio::test]
async fn model_version_notes_round_trip_over_http() {
    let server = boot().await;
    let created = post_json(
        server.addr,
        "/api/models",
        serde_json::json!({ "name": "iris-logreg", "task": "classification" }),
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(
        created.0,
        reqwest::StatusCode::OK,
        "create model: {}",
        created.1
    );
    let model_id = created.1["id"].as_str().expect("model id").to_string();
    let registered = post_json(
        server.addr,
        &format!("/api/models/{model_id}/versions"),
        serde_json::json!({
            "artifact_path": "artifacts/model.json",
            "metrics": { "accuracy": 0.96 },
            "notes": "treino ao vivo"
        }),
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(
        registered.0,
        reqwest::StatusCode::OK,
        "register version: {}",
        registered.1
    );
    assert_eq!(registered.1["notes"], "treino ao vivo");

    let loaded = get_json(server.addr, &format!("/api/models/{model_id}")).await;
    assert_eq!(loaded.0, reqwest::StatusCode::OK, "get model: {}", loaded.1);
    assert_eq!(loaded.1["versions"][0]["notes"], "treino ao vivo");

    let listed = get_json(server.addr, "/api/models").await;
    assert_eq!(
        listed.0,
        reqwest::StatusCode::OK,
        "list models: {}",
        listed.1
    );
    let models = listed.1.as_array().cloned().unwrap_or_default();
    let found = models
        .iter()
        .find(|item| item["id"].as_str() == Some(model_id.as_str()))
        .expect("registered model in list");
    assert_eq!(found["versions"][0]["notes"], "treino ao vivo");
}

#[tokio::test]
async fn run_finish_notes_round_trip_over_http() {
    let server = boot().await;
    let experiment = post_json(
        server.addr,
        "/api/experiments",
        serde_json::json!({ "name": "notes-check" }),
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(
        experiment.0,
        reqwest::StatusCode::OK,
        "create experiment: {}",
        experiment.1
    );
    let experiment_id = experiment.1["id"].as_str().expect("experiment id");
    let run = post_json(
        server.addr,
        "/api/runs",
        serde_json::json!({ "experiment_id": experiment_id, "name": "run-notes" }),
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(run.0, reqwest::StatusCode::OK, "start run: {}", run.1);
    let run_id = run.1["id"].as_str().expect("run id").to_string();

    let finished = post_json(
        server.addr,
        &format!("/api/runs/{run_id}/finish"),
        serde_json::json!({ "status": "completed", "notes": "test_accuracy=0.967" }),
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(
        finished.0,
        reqwest::StatusCode::OK,
        "finish run: {}",
        finished.1
    );
    assert_eq!(finished.1["notes"], "test_accuracy=0.967");

    let loaded = get_json(server.addr, &format!("/api/runs/{run_id}")).await;
    assert_eq!(loaded.0, reqwest::StatusCode::OK, "get run: {}", loaded.1);
    assert_eq!(loaded.1["notes"], "test_accuracy=0.967");

    let listed = get_json(server.addr, "/api/runs").await;
    assert_eq!(listed.0, reqwest::StatusCode::OK, "list runs: {}", listed.1);
    let runs = listed.1.as_array().cloned().unwrap_or_default();
    let found = runs
        .iter()
        .find(|item| item["id"].as_str() == Some(run_id.as_str()))
        .expect("finished run in list");
    assert_eq!(found["notes"], "test_accuracy=0.967");
}

#[tokio::test]
async fn terminal_websocket_applies_resize_on_a_live_pty() {
    let server = boot().await;
    let url = format!("ws://{}/api/terminal", server.addr);
    let (mut socket, _) = tokio::time::timeout(
        Duration::from_secs(8),
        tokio_tungstenite::connect_async(&url),
    )
    .await
    .expect("terminal websocket timed out")
    .expect("terminal websocket");

    let mut output = String::new();
    collect_until(&mut socket, &mut output, ">", Duration::from_secs(8)).await;

    socket
        .send(Message::Text(
            r#"{"type":"resize","cols":96,"rows":28}"#.into(),
        ))
        .await
        .expect("resize");
    tokio::time::sleep(Duration::from_millis(200)).await;

    let command = if cfg!(windows) {
        "python -c \"import shutil; s=shutil.get_terminal_size(); print('SIZE', s.columns, s.lines)\"\r"
    } else {
        "python3 -c \"import shutil; s=shutil.get_terminal_size(); print('SIZE', s.columns, s.lines)\"\n"
    };
    socket
        .send(Message::Text(command.into()))
        .await
        .expect("size command");

    collect_until(&mut socket, &mut output, "SIZE 96", Duration::from_secs(12)).await;
    let _ = tokio::time::timeout(Duration::from_secs(2), socket.close(None)).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        output.contains("SIZE 96 28") || output.contains("SIZE 96  28"),
        "terminal output: {output:?}"
    );
}
