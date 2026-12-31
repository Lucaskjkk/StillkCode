use std::collections::HashMap;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::{Query, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use stillk_engine::store::{RepoHost, RepoOAuthApp};
use stillk_engine::{EngineError, Result};
use uuid::Uuid;

use crate::repos;
use crate::AppState;

#[derive(Clone)]
pub struct Session {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub base_url: String,
    pub state: String,
    pub code_verifier: String,
    pub status: String,
    pub error: String,
    pub host: Option<RepoHost>,
    pub authorize_url: String,
}

pub fn new_session(kind: &str, name: &str, base_url: &str, authorize_url: String) -> Session {
    Session {
        id: Uuid::new_v4().to_string(),
        kind: kind.to_string(),
        name: name.to_string(),
        base_url: base_url.to_string(),
        state: Uuid::new_v4().to_string(),
        code_verifier: pkce_verifier(),
        status: "pending".into(),
        error: String::new(),
        host: None,
        authorize_url,
    }
}

pub fn session_json(session: &Session) -> Value {
    json!({
        "id": session.id,
        "kind": session.kind,
        "status": session.status,
        "error": session.error,
        "authorize_url": session.authorize_url,
        "host": session.host,
    })
}

pub fn github_begin_url(oauth_base: &str, session_id: &str) -> String {
    format!("{oauth_base}/oauth/github/begin?session={session_id}")
}

pub fn open_browser(url: &str) -> Result<()> {
    if !allowed_browser_url(url) {
        return Err(EngineError::msg("não foi possível abrir o navegador"));
    }
    let spawned = {
        #[cfg(target_os = "windows")]
        {
            Command::new("cmd").args(["/C", "start", "", url]).spawn()
        }
        #[cfg(target_os = "macos")]
        {
            Command::new("open").arg(url).spawn()
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            Command::new("xdg-open").arg(url).spawn()
        }
    };
    spawned
        .map(|_| ())
        .map_err(|_| EngineError::msg("não foi possível abrir o navegador"))
}

fn allowed_browser_url(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://127.0.0.1:"))
        && !url.contains('"')
        && !url.contains(' ')
        && !url.contains('\n')
}

pub async fn github_begin(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Some(session_id) = query.get("session").cloned() else {
        return html_page("Authorization session missing.", false);
    };
    let prepared = {
        let guard = state.inner.lock();
        let Some(session) = guard.oauth.get(&session_id).cloned() else {
            return html_page("Authorization session missing.", false);
        };
        let app = guard.store.repo_oauth_app("github").ok().flatten();
        let connected = guard.store.has_repo_host_kind("github").unwrap_or(false);
        let oauth_base = guard.oauth_base.clone();
        (session, app, connected, oauth_base)
    };
    let (session, app, connected, oauth_base) = prepared;
    match app {
        None => Html(github_manifest_page(&oauth_base, &session.state)).into_response(),
        Some(app) if !connected => Redirect::temporary(&format!(
            "https://github.com/apps/{}/installations/new",
            app.slug
        ))
        .into_response(),
        Some(app) => Redirect::temporary(&github_authorize_url(
            &app,
            &oauth_base,
            &session.state,
            &session.code_verifier,
        ))
        .into_response(),
    }
}

pub async fn github_manifest(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Some(code) = query.get("code").cloned() else {
        return html_page("GitHub did not return the app registration code.", false);
    };
    let state_value = query.get("state").cloned().unwrap_or_default();
    let session_id = {
        let guard = state.inner.lock();
        guard
            .oauth
            .values()
            .find(|session| session.kind == "github" && session.state == state_value)
            .map(|session| session.id.clone())
    };
    let Some(session_id) = session_id else {
        return html_page("Authorization session missing.", false);
    };
    let oauth_base = state.inner.lock().oauth_base.clone();
    match convert_manifest(&code, &oauth_base).await {
        Ok(app) => {
            let slug = app.slug.clone();
            {
                let guard = state.inner.lock();
                if let Err(err) = guard.store.save_repo_oauth_app(&app) {
                    drop(guard);
                    fail_session(&state, &session_id, &err.to_string());
                    return html_page(&err.to_string(), false);
                }
            }
            let install = format!("https://github.com/apps/{slug}/installations/new");
            Redirect::temporary(&install).into_response()
        }
        Err(err) => {
            fail_session(&state, &session_id, &err.to_string());
            html_page(&err.to_string(), false)
        }
    }
}

pub async fn github_callback(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Some(error) = query.get("error") {
        let session_id = pending_github_session(&state, query.get("state").map(String::as_str));
        if let Some(session_id) = session_id {
            fail_session(&state, &session_id, "autorização cancelada");
        }
        return html_page(error, false);
    }
    let Some(code) = query.get("code").cloned() else {
        if query.contains_key("installation_id") {
            if let Some(session) =
                pending_github_session_data(&state, query.get("state").map(String::as_str))
            {
                let app = state
                    .inner
                    .lock()
                    .store
                    .repo_oauth_app("github")
                    .ok()
                    .flatten();
                let oauth_base = state.inner.lock().oauth_base.clone();
                if let Some(app) = app {
                    return Redirect::temporary(&github_authorize_url(
                        &app,
                        &oauth_base,
                        &session.state,
                        &session.code_verifier,
                    ))
                    .into_response();
                }
            }
        }
        return html_page("GitHub did not return an authorization code.", false);
    };
    let Some(session) = pending_github_session_data(&state, query.get("state").map(String::as_str))
    else {
        return html_page("Authorization session missing.", false);
    };
    let app = {
        let guard = state.inner.lock();
        guard.store.repo_oauth_app("github").ok().flatten()
    };
    let Some(app) = app else {
        fail_session(
            &state,
            &session.id,
            "aplicativo GitHub ainda não foi criado",
        );
        return html_page("GitHub app is not registered yet.", false);
    };
    let oauth_base = if app.callback_base.is_empty() {
        state.inner.lock().oauth_base.clone()
    } else {
        app.callback_base.clone()
    };
    let verifier = query
        .get("state")
        .filter(|value| *value == &session.state)
        .map(|_| session.code_verifier.as_str());
    match exchange_github_code(&app, &oauth_base, &code, verifier).await {
        Ok(tokens) => match finish_github(&state, &session, &tokens).await {
            Ok(()) => html_page(
                "GitHub authorization complete. You can return to StillkCode.",
                true,
            ),
            Err(err) => {
                fail_session(&state, &session.id, &err.to_string());
                html_page(&err.to_string(), false)
            }
        },
        Err(err) => {
            fail_session(&state, &session.id, &err.to_string());
            html_page(&err.to_string(), false)
        }
    }
}

pub fn spawn_credential_login(state: AppState, session_id: String) {
    tokio::spawn(async move {
        let (kind, base_url, name) = {
            let guard = state.inner.lock();
            let Some(session) = guard.oauth.get(&session_id) else {
                return;
            };
            (
                session.kind.clone(),
                session.base_url.clone(),
                session.name.clone(),
            )
        };
        let result = tokio::task::spawn_blocking({
            let kind = kind.clone();
            let base_url = base_url.clone();
            move || credential_token(&kind, &base_url)
        })
        .await;
        let token = match result {
            Ok(Ok(token)) => token,
            Ok(Err(err)) => {
                fail_session(&state, &session_id, &err.to_string());
                return;
            }
            Err(err) => {
                fail_session(&state, &session_id, &err.to_string());
                return;
            }
        };
        match repos::verify(&kind, &base_url, &token).await {
            Ok(account) => {
                let saved = {
                    let guard = state.inner.lock();
                    guard
                        .store
                        .save_repo_host(&kind, &name, &base_url, &token, &account)
                };
                match saved {
                    Ok(host) => complete_session(&state, &session_id, host),
                    Err(err) => fail_session(&state, &session_id, &err.to_string()),
                }
            }
            Err(err) => fail_session(&state, &session_id, &err.to_string()),
        }
    });
}

pub async fn refresh_host_if_needed(
    store_update: impl FnOnce(&str, &str, &str, i64) -> Result<()>,
    app: Option<RepoOAuthApp>,
    host: &mut stillk_engine::store::RepoHostAuth,
) -> Result<()> {
    if host.kind != "github" || host.refresh_token.is_empty() || host.token_expires_at == 0 {
        return Ok(());
    }
    let now = now_secs();
    if host.token_expires_at > now + 60 {
        return Ok(());
    }
    let Some(app) = app else {
        return Err(EngineError::msg("autorize o GitHub novamente"));
    };
    let refreshed = refresh_github_token(&app, &host.refresh_token).await?;
    store_update(
        &host.id,
        &refreshed.access_token,
        &refreshed.refresh_token,
        refreshed.expires_at,
    )?;
    host.token = refreshed.access_token;
    host.refresh_token = refreshed.refresh_token;
    host.token_expires_at = refreshed.expires_at;
    Ok(())
}

fn credential_token(kind: &str, base_url: &str) -> Result<String> {
    let (host, path) = credential_target(kind, base_url)?;
    let mut command = credential_command()?;
    let mut child = command
        .env("GCM_INTERACTIVE", "always")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| EngineError::msg("não foi possível iniciar a autorização no navegador"))?;
    {
        let stdin = child.stdin.as_mut().ok_or_else(|| {
            EngineError::msg("não foi possível iniciar a autorização no navegador")
        })?;
        let mut payload = format!("protocol=https\nhost={host}\n");
        if !path.is_empty() {
            payload.push_str(&format!("path={path}\n"));
        }
        payload.push('\n');
        stdin
            .write_all(payload.as_bytes())
            .map_err(|_| EngineError::msg("não foi possível iniciar a autorização no navegador"))?;
    }
    let started = SystemTime::now();
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|_| EngineError::msg("autorização cancelada"))?
        {
            let mut stdout = String::new();
            if let Some(out) = child.stdout.as_mut() {
                let _ = out.read_to_string(&mut stdout);
            }
            if !status.success() {
                return Err(EngineError::msg("autorização cancelada"));
            }
            return stdout
                .lines()
                .find_map(|line| line.strip_prefix("password=").map(str::to_string))
                .filter(|token| !token.is_empty())
                .ok_or_else(|| EngineError::msg("autorização cancelada"));
        }
        if started.elapsed().unwrap_or(Duration::from_secs(0)) > Duration::from_secs(600) {
            let _ = child.kill();
            return Err(EngineError::msg("autorização expirou"));
        }
        std::thread::sleep(Duration::from_millis(400));
    }
}

fn credential_command() -> Result<Command> {
    if let Some(path) = credential_manager_path() {
        let mut command = Command::new(path);
        command.arg("get");
        return Ok(command);
    }
    let mut command = Command::new("git");
    command.args(["-c", "credential.helper=manager", "credential", "fill"]);
    Ok(command)
}

fn credential_manager_path() -> Option<std::path::PathBuf> {
    if let Ok(path) = std::env::var("GIT_CREDENTIAL_MANAGER") {
        let path = std::path::PathBuf::from(path);
        if path.exists() {
            return Some(path);
        }
    }
    let names = if cfg!(windows) {
        ["git-credential-manager.exe", "git-credential-manager"]
    } else {
        ["git-credential-manager", "git-credential-manager.exe"]
    };
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }
    if let Ok(output) = Command::new("git").arg("--exec-path").output() {
        if output.status.success() {
            let exec = String::from_utf8_lossy(&output.stdout).trim().to_string();
            for name in names {
                let candidate = std::path::PathBuf::from(&exec).join(name);
                if candidate.exists() {
                    return Some(candidate);
                }
                if let Some(parent) = std::path::PathBuf::from(&exec).parent() {
                    let sibling = parent.join("bin").join(name);
                    if sibling.exists() {
                        return Some(sibling);
                    }
                }
            }
        }
    }
    None
}

fn credential_target(kind: &str, base_url: &str) -> Result<(String, String)> {
    match kind {
        "gitlab" => Ok((host_of(base_url, "gitlab.com"), String::new())),
        "bitbucket" => Ok(("bitbucket.org".into(), String::new())),
        "azure" => {
            let org = base_url
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_string();
            if org.is_empty() || org == "dev.azure.com" {
                return Err(EngineError::msg("informe a organização"));
            }
            Ok(("dev.azure.com".into(), org))
        }
        _ => Err(EngineError::msg("tipo de repositório não suportado")),
    }
}

fn host_of(base_url: &str, fallback: &str) -> String {
    base_url
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .filter(|value| !value.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

async fn finish_github(state: &AppState, session: &Session, tokens: &TokenSet) -> Result<()> {
    let account = repos::verify("github", &session.base_url, &tokens.access_token).await?;
    let host = {
        let guard = state.inner.lock();
        let host = guard.store.save_repo_host(
            "github",
            &session.name,
            &session.base_url,
            &tokens.access_token,
            &account,
        )?;
        guard.store.save_repo_host_tokens(
            &host.id,
            &tokens.access_token,
            &tokens.refresh_token,
            tokens.expires_at,
        )?;
        host
    };
    complete_session(state, &session.id, host);
    Ok(())
}

async fn convert_manifest(code: &str, oauth_base: &str) -> Result<RepoOAuthApp> {
    let client = http()?;
    let response = client
        .post(format!(
            "https://api.github.com/app-manifests/{code}/conversions"
        ))
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "StillkCode")
        .send()
        .await
        .map_err(|_| EngineError::msg("falha ao conectar no serviço de repositório"))?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        return Err(EngineError::msg(
            "não foi possível registrar o aplicativo GitHub",
        ));
    }
    Ok(RepoOAuthApp {
        kind: "github".into(),
        client_id: required(&body, "client_id")?,
        client_secret: required(&body, "client_secret")?,
        slug: required(&body, "slug")?,
        callback_base: oauth_base.to_string(),
    })
}

struct TokenSet {
    access_token: String,
    refresh_token: String,
    expires_at: i64,
}

async fn exchange_github_code(
    app: &RepoOAuthApp,
    oauth_base: &str,
    code: &str,
    verifier: Option<&str>,
) -> Result<TokenSet> {
    let redirect = format!("{oauth_base}/oauth/github/callback");
    let mut form = vec![
        ("client_id", app.client_id.as_str()),
        ("client_secret", app.client_secret.as_str()),
        ("code", code),
        ("redirect_uri", redirect.as_str()),
    ];
    if let Some(verifier) = verifier {
        form.push(("code_verifier", verifier));
    }
    token_request(&form).await
}

async fn refresh_github_token(app: &RepoOAuthApp, refresh_token: &str) -> Result<TokenSet> {
    token_request(&[
        ("client_id", app.client_id.as_str()),
        ("client_secret", app.client_secret.as_str()),
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
    ])
    .await
}

async fn token_request(form: &[(&str, &str)]) -> Result<TokenSet> {
    let client = http()?;
    let response = client
        .post("https://github.com/login/oauth/access_token")
        .header("Accept", "application/json")
        .header("User-Agent", "StillkCode")
        .form(form)
        .send()
        .await
        .map_err(|_| EngineError::msg("falha ao conectar no serviço de repositório"))?;
    let body: Value = response.json().await.unwrap_or(Value::Null);
    let access = body
        .get("access_token")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if access.is_empty() {
        let detail = body
            .get("error_description")
            .or_else(|| body.get("error"))
            .and_then(Value::as_str)
            .unwrap_or("autorização cancelada");
        return Err(EngineError::msg(detail.to_string()));
    }
    let expires_in = body.get("expires_in").and_then(Value::as_i64).unwrap_or(0);
    Ok(TokenSet {
        access_token: access,
        refresh_token: body
            .get("refresh_token")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        expires_at: if expires_in > 0 {
            now_secs() + expires_in
        } else {
            0
        },
    })
}

fn github_manifest_page(oauth_base: &str, state: &str) -> String {
    let manifest = json!({
        "name": "StillkCode",
        "url": "https://github.com/Lucaskjkk/StillkCode",
        "hook_attributes": {
            "url": "https://github.com/Lucaskjkk/StillkCode",
            "active": false
        },
        "redirect_url": format!("{oauth_base}/oauth/github/manifest"),
        "callback_urls": [format!("{oauth_base}/oauth/github/callback")],
        "description": "Local StillkCode connection for repository access.",
        "public": false,
        "default_permissions": {
            "contents": "write",
            "metadata": "read",
            "pull_requests": "read",
            "issues": "read"
        },
        "default_events": [],
        "request_oauth_on_install": true
    });
    let manifest_attr = html_escape(&manifest.to_string());
    let state_attr = html_escape(state);
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>StillkCode</title></head>\
         <body><p>Redirecting to GitHub…</p>\
         <form id=\"manifest\" action=\"https://github.com/settings/apps/new?state={state_attr}\" method=\"post\">\
         <input type=\"hidden\" name=\"manifest\" value=\"{manifest_attr}\">\
         <noscript><button type=\"submit\">Continue to GitHub</button></noscript>\
         </form><script>document.getElementById('manifest').submit()</script></body></html>"
    )
}

fn github_authorize_url(
    app: &RepoOAuthApp,
    oauth_base: &str,
    state: &str,
    verifier: &str,
) -> String {
    let redirect = format!("{oauth_base}/oauth/github/callback");
    format!(
        "https://github.com/login/oauth/authorize?client_id={}&redirect_uri={}&state={}&code_challenge={}&code_challenge_method=S256&scope=offline_access",
        urlencoding(&app.client_id),
        urlencoding(&redirect),
        urlencoding(state),
        urlencoding(&pkce_challenge(verifier)),
    )
}

fn pending_github_session(state: &AppState, expected: Option<&str>) -> Option<String> {
    pending_github_session_data(state, expected).map(|session| session.id)
}

fn pending_github_session_data(state: &AppState, expected: Option<&str>) -> Option<Session> {
    let guard = state.inner.lock();
    if let Some(expected) = expected.filter(|value| !value.is_empty()) {
        return guard
            .oauth
            .values()
            .find(|session| session.kind == "github" && session.state == expected)
            .cloned();
    }
    let mut pending: Vec<_> = guard
        .oauth
        .values()
        .filter(|session| session.kind == "github" && session.status == "pending")
        .cloned()
        .collect();
    if pending.len() == 1 {
        pending.pop()
    } else {
        None
    }
}

fn complete_session(state: &AppState, session_id: &str, host: RepoHost) {
    let mut guard = state.inner.lock();
    if let Some(session) = guard.oauth.get_mut(session_id) {
        session.status = "done".into();
        session.error.clear();
        session.host = Some(host);
    }
}

fn fail_session(state: &AppState, session_id: &str, error: &str) {
    let mut guard = state.inner.lock();
    if let Some(session) = guard.oauth.get_mut(session_id) {
        session.status = "error".into();
        session.error = error.to_string();
    }
}

fn html_page(message: &str, ok: bool) -> Response {
    let color = if ok { "#d5d8de" } else { "#c98989" };
    Html(format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>StillkCode</title></head>\
         <body style=\"font-family:sans-serif;background:#101114;color:{color};padding:32px\">\
         <p>{}</p></body></html>",
        html_escape(message)
    ))
    .into_response()
}

fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn required(body: &Value, key: &str) -> Result<String> {
    body.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| EngineError::msg("não foi possível registrar o aplicativo GitHub"))
}

fn http() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| EngineError::msg("não foi possível iniciar o cliente HTTP"))
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs() as i64)
        .unwrap_or(0)
}

fn pkce_verifier() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

fn pkce_challenge(verifier: &str) -> String {
    b64url(&Sha256::digest(verifier.as_bytes()))
}

fn b64url(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    let mut index = 0;
    while index < bytes.len() {
        let b0 = bytes[index];
        let b1 = if index + 1 < bytes.len() {
            bytes[index + 1]
        } else {
            0
        };
        let b2 = if index + 2 < bytes.len() {
            bytes[index + 2]
        } else {
            0
        };
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if index + 1 < bytes.len() {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        }
        if index + 2 < bytes.len() {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        }
        index += 3;
    }
    out
}

fn urlencoding(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

pub fn choose_oauth_port(data_dir: &std::path::Path) -> u16 {
    let path = data_dir.join("oauth-port");
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(port) = text.trim().parse::<u16>() {
            if port > 0 {
                return port;
            }
        }
    }
    7430
}

pub fn save_oauth_port(data_dir: &std::path::Path, port: u16) {
    let _ = std::fs::write(data_dir.join("oauth-port"), port.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_posts_to_github_with_local_callback() {
        let page = github_manifest_page("http://127.0.0.1:7430", "abc");
        assert!(page.contains("https://github.com/settings/apps/new?state=abc"));
        assert!(page.contains("http://127.0.0.1:7430/oauth/github/callback"));
        assert!(!page.contains("access token"));
    }

    #[test]
    fn pkce_challenge_is_base64url() {
        let challenge = pkce_challenge("stillk-verifier-stillk-verifier-stillk-ver");
        assert_eq!(challenge.len(), 43);
        assert!(!challenge.contains('+'));
        assert!(!challenge.contains('/'));
        assert!(!challenge.contains('='));
    }

    #[test]
    fn browser_urls_must_be_https_or_local() {
        assert!(allowed_browser_url(
            "https://github.com/login/oauth/authorize"
        ));
        assert!(allowed_browser_url(
            "http://127.0.0.1:7430/oauth/github/begin"
        ));
        assert!(!allowed_browser_url("http://example.com"));
        assert!(!allowed_browser_url("https://github.com/login oauth"));
        assert!(!allowed_browser_url("file:///etc/passwd"));
    }
}
