use std::io::{Read, Write};
use std::path::PathBuf;
use std::thread;

use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use serde::Deserialize;
use tokio::sync::mpsc;

const MIN_DIM: u16 = 2;
const MAX_DIM: u16 = 500;

#[derive(Debug, Deserialize)]
struct ResizeMessage {
    #[serde(rename = "type")]
    kind: String,
    cols: u16,
    rows: u16,
}

pub fn parse_resize(text: &str) -> Option<PtySize> {
    let parsed: ResizeMessage = serde_json::from_str(text).ok()?;
    if parsed.kind != "resize" {
        return None;
    }
    if parsed.cols < MIN_DIM
        || parsed.rows < MIN_DIM
        || parsed.cols > MAX_DIM
        || parsed.rows > MAX_DIM
    {
        return None;
    }
    Some(PtySize {
        rows: parsed.rows,
        cols: parsed.cols,
        pixel_width: 0,
        pixel_height: 0,
    })
}

pub async fn handle(socket: WebSocket, cwd: PathBuf) {
    let pty_system = native_pty_system();
    let pair = match pty_system.openpty(PtySize {
        rows: 28,
        cols: 110,
        pixel_width: 0,
        pixel_height: 0,
    }) {
        Ok(pair) => pair,
        Err(err) => {
            let (mut sender, _) = socket.split();
            let _ = sender
                .send(Message::Text(
                    format!("terminal indisponível: {err}").into(),
                ))
                .await;
            return;
        }
    };

    let mut cmd = if cfg!(windows) {
        CommandBuilder::new("powershell.exe")
    } else {
        CommandBuilder::new("bash")
    };
    cmd.cwd(&cwd);
    if let Err(err) = pair.slave.spawn_command(cmd) {
        let (mut sender, _) = socket.split();
        let _ = sender
            .send(Message::Text(
                format!("terminal indisponível: {err}").into(),
            ))
            .await;
        return;
    }

    let mut reader = match pair.master.try_clone_reader() {
        Ok(reader) => reader,
        Err(_) => return,
    };
    let mut writer = match pair.master.take_writer() {
        Ok(writer) => writer,
        Err(_) => return,
    };

    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
    thread::spawn(move || {
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if tx.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    let (mut sender, mut receiver) = socket.split();
    let send_task = tokio::spawn(async move {
        while let Some(chunk) = rx.recv().await {
            let text = String::from_utf8_lossy(&chunk).to_string();
            if sender.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    });

    while let Some(Ok(message)) = receiver.next().await {
        match message {
            Message::Text(text) => {
                if let Some(size) = parse_resize(&text) {
                    let _ = pair.master.resize(size);
                    continue;
                }
                if writer.write_all(text.as_bytes()).is_err() {
                    break;
                }
                let _ = writer.flush();
            }
            Message::Binary(bytes) => {
                if writer.write_all(&bytes).is_err() {
                    break;
                }
                let _ = writer.flush();
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
    send_task.abort();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_resize_messages() {
        let size = parse_resize(r#"{"type":"resize","cols":120,"rows":32}"#).unwrap();
        assert_eq!(size.cols, 120);
        assert_eq!(size.rows, 32);
    }

    #[test]
    fn ignores_plain_input_and_invalid_sizes() {
        assert!(parse_resize("ls").is_none());
        assert!(parse_resize(r#"{"type":"resize","cols":1,"rows":32}"#).is_none());
        assert!(parse_resize(r#"{"type":"input","cols":80,"rows":24}"#).is_none());
        assert!(parse_resize(r#"{"cols":80,"rows":24}"#).is_none());
    }
}
