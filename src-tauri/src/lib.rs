use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            stillk_server::init_tracing();
            let web = resolve_web_dir(app)?;
            let sample = resolve_sample_dir(app);
            let workspace = prepare_workspace(sample.as_deref())?;
            let port = free_port()?;
            let config = stillk_server::ServerConfig {
                host: "127.0.0.1".into(),
                port,
                workspace: Some(workspace),
                web: Some(web),
            };
            thread::spawn(move || {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                    .expect("runtime");
                if let Err(error) = runtime.block_on(stillk_server::serve(config)) {
                    eprintln!("StillkCode server: {error}");
                }
            });
            wait_until_ready(port)?;
            let url = format!("http://127.0.0.1:{port}");
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url.parse()?))
                .title("StillkCode")
                .inner_size(1440.0, 920.0)
                .min_inner_size(1100.0, 720.0)
                .center()
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("falha ao iniciar o StillkCode");
}

fn resolve_web_dir(app: &tauri::App) -> anyhow::Result<PathBuf> {
    if let Ok(resources) = app.path().resource_dir() {
        for candidate in [resources.join("web"), resources.join("dist"), resources.clone()] {
            if candidate.join("index.html").exists() {
                return Ok(candidate);
            }
        }
    }
    let fallback = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../web/dist");
    if fallback.join("index.html").exists() {
        return Ok(fallback);
    }
    anyhow::bail!("interface web não encontrada; rode npm --prefix web run build")
}

fn resolve_sample_dir(app: &tauri::App) -> Option<PathBuf> {
    if let Ok(resources) = app.path().resource_dir() {
        let bundled = resources.join("samples").join("iris-classifier");
        if bundled.exists() {
            return Some(bundled);
        }
        let flat = resources.join("iris-classifier");
        if flat.exists() {
            return Some(flat);
        }
    }
    let fallback = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../samples/iris-classifier");
    fallback.exists().then_some(fallback)
}

fn prepare_workspace(sample: Option<&Path>) -> anyhow::Result<PathBuf> {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let workspace = home.join(".stillkcode").join("workspace");
    fs::create_dir_all(&workspace)?;
    let empty = fs::read_dir(&workspace)?.next().is_none();
    if empty {
        if let Some(sample) = sample {
            copy_dir(sample, &workspace)?;
        }
    }
    Ok(workspace)
}

fn copy_dir(from: &Path, to: &Path) -> anyhow::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == ".git" {
            continue;
        }
        let target = to.join(&name);
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn free_port() -> anyhow::Result<u16> {
    loop {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        if !(7430..=7440).contains(&port) {
            return Ok(port);
        }
    }
}

fn wait_until_ready(port: u16) -> anyhow::Result<()> {
    for _ in 0..80 {
        if health_ok(port) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    anyhow::bail!("o servidor local não respondeu a tempo")
}

fn health_ok(port: u16) -> bool {
    use std::io::{Read, Write};
    use std::net::TcpStream;

    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
    if stream
        .write_all(b"GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .is_err()
    {
        return false;
    }
    let mut body = String::new();
    stream.read_to_string(&mut body).is_ok() && body.contains("\"ok\":true")
}
