use std::path::PathBuf;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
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
