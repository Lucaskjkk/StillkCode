use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;
use stillk_server::{bind, ServerConfig};
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

static HOME_LOCK: Mutex<()> = Mutex::const_new(());

struct TestServer {
    addr: std::net::SocketAddr,
    home: PathBuf,
    task: JoinHandle<()>,
    _guard: tokio::sync::MutexGuard<'static, ()>,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_dir_all(&self.home);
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
        workspace: Some(sample_workspace()),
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

#[tokio::test]
async fn missing_resources_return_404_bodies() {
    let server = boot().await;
    let cases = [
        "/api/runs/missing-run",
        "/api/files/read?path=missing.txt",
        "/api/models/missing-model",
        "/api/chats/missing-chat",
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
}
