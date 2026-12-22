use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use stillk_engine::store::RepoHostAuth;
use stillk_engine::{EngineError, Result};

#[derive(Debug, Clone, Serialize)]
pub struct RemoteRepo {
    pub name: String,
    pub full_name: String,
    pub clone_url: String,
    pub private: bool,
}

pub fn default_base(kind: &str) -> &'static str {
    match kind {
        "github" => "https://api.github.com",
        "gitlab" => "https://gitlab.com",
        "bitbucket" => "https://api.bitbucket.org/2.0",
        "azure" => "https://dev.azure.com",
        _ => "",
    }
}

pub async fn verify(kind: &str, base_url: &str, token: &str) -> Result<String> {
    let client = client()?;
    match kind {
        "github" => {
            let body = get_json(
                &client,
                &format!("{}/user", base_url.trim_end_matches('/')),
                token,
                "github",
            )
            .await?;
            Ok(body
                .get("login")
                .and_then(Value::as_str)
                .unwrap_or("github")
                .to_string())
        }
        "gitlab" => {
            let body = get_json(
                &client,
                &format!("{}/api/v4/user", base_url.trim_end_matches('/')),
                token,
                "gitlab",
            )
            .await?;
            Ok(body
                .get("username")
                .and_then(Value::as_str)
                .unwrap_or("gitlab")
                .to_string())
        }
        "bitbucket" => {
            let body = get_json(
                &client,
                &format!("{}/user", base_url.trim_end_matches('/')),
                token,
                "bitbucket",
            )
            .await?;
            Ok(body
                .get("username")
                .or_else(|| body.get("display_name"))
                .and_then(Value::as_str)
                .unwrap_or("bitbucket")
                .to_string())
        }
        "azure" => {
            let body = get_json(
                &client,
                &format!(
                    "{}/_apis/projects?api-version=7.1",
                    base_url.trim_end_matches('/')
                ),
                token,
                "azure",
            )
            .await?;
            let count = body
                .get("count")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            Ok(format!("{count} projetos"))
        }
        _ => Err(EngineError::msg("tipo de repositório não suportado")),
    }
}

pub async fn list_repos(host: &RepoHostAuth) -> Result<Vec<RemoteRepo>> {
    let client = client()?;
    let base = host.base_url.trim_end_matches('/');
    match host.kind.as_str() {
        "github" => {
            let body = get_json(
                &client,
                &format!("{base}/user/repos?per_page=100&sort=updated"),
                &host.token,
                "github",
            )
            .await?;
            Ok(body
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|item| {
                    Some(RemoteRepo {
                        name: item.get("name")?.as_str()?.to_string(),
                        full_name: item.get("full_name")?.as_str()?.to_string(),
                        clone_url: item.get("clone_url")?.as_str()?.to_string(),
                        private: item.get("private").and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .collect())
        }
        "gitlab" => {
            let body = get_json(
                &client,
                &format!("{base}/api/v4/projects?membership=true&simple=true&per_page=100&order_by=last_activity_at"),
                &host.token,
                "gitlab",
            )
            .await?;
            Ok(body
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|item| {
                    let path = item.get("path_with_namespace")?.as_str()?.to_string();
                    Some(RemoteRepo {
                        name: item.get("name")?.as_str()?.to_string(),
                        full_name: path.clone(),
                        clone_url: item
                            .get("http_url_to_repo")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                            .unwrap_or_else(|| format!("{base}/{path}.git")),
                        private: item.get("visibility").and_then(Value::as_str) != Some("public"),
                    })
                })
                .collect())
        }
        "bitbucket" => {
            let body = get_json(
                &client,
                &format!("{base}/repositories?role=member&pagelen=100"),
                &host.token,
                "bitbucket",
            )
            .await?;
            Ok(body
                .get("values")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|item| {
                    let full_name = item.get("full_name")?.as_str()?.to_string();
                    let clone_url = item
                        .pointer("/links/clone")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .find(|link| link.get("name").and_then(Value::as_str) == Some("https"))
                        .and_then(|link| link.get("href"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    Some(RemoteRepo {
                        name: item.get("name")?.as_str()?.to_string(),
                        full_name,
                        clone_url,
                        private: item.get("is_private").and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .collect())
        }
        "azure" => {
            let projects = get_json(
                &client,
                &format!("{base}/_apis/projects?api-version=7.1"),
                &host.token,
                "azure",
            )
            .await?;
            let mut repos = Vec::new();
            for project in projects.get("value").and_then(Value::as_array).into_iter().flatten() {
                let Some(project_name) = project.get("name").and_then(Value::as_str) else {
                    continue;
                };
                let body = get_json(
                    &client,
                    &format!("{base}/{project_name}/_apis/git/repositories?api-version=7.1"),
                    &host.token,
                    "azure",
                )
                .await?;
                for item in body.get("value").and_then(Value::as_array).into_iter().flatten() {
                    let Some(name) = item.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    let clone_url = item
                        .get("remoteUrl")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    repos.push(RemoteRepo {
                        name: name.to_string(),
                        full_name: format!("{project_name}/{name}"),
                        clone_url,
                        private: true,
                    });
                }
            }
            Ok(repos)
        }
        _ => Err(EngineError::msg("tipo de repositório não suportado")),
    }
}

pub fn authenticated_clone_url(kind: &str, clone_url: &str, token: &str) -> String {
    if token.is_empty() || !clone_url.starts_with("https://") {
        return clone_url.to_string();
    }
    let user = match kind {
        "gitlab" => "oauth2",
        "bitbucket" => "x-token-auth",
        "azure" => "pat",
        _ => "x-access-token",
    };
    let encoded = urlencoding_token(token);
    clone_url.replacen("https://", &format!("https://{user}:{encoded}@"), 1)
}

pub fn public_clone_url(url: &str) -> String {
    let Some(rest) = url.strip_prefix("https://") else {
        return url.to_string();
    };
    if let Some((_, host)) = rest.split_once('@') {
        format!("https://{host}")
    } else {
        url.to_string()
    }
}

fn client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("StillkCode")
        .build()
        .map_err(|_| EngineError::msg("não foi possível iniciar o cliente HTTP"))
}

async fn get_json(
    client: &reqwest::Client,
    url: &str,
    token: &str,
    kind: &str,
) -> Result<Value> {
    let mut request = client.get(url);
    request = match kind {
        "gitlab" => request.header("PRIVATE-TOKEN", token),
        "azure" => request.basic_auth("", Some(token)),
        "bitbucket" if token.contains(':') => {
            let (user, pass) = token.split_once(':').unwrap_or(("", token));
            request.basic_auth(user, Some(pass))
        }
        _ => request.bearer_auth(token),
    };
    let response = request
        .send()
        .await
        .map_err(|_| EngineError::msg("falha ao conectar no serviço de repositório"))?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        let detail = body
            .get("message")
            .or_else(|| body.pointer("/error/message"))
            .and_then(Value::as_str)
            .unwrap_or("credencial recusada");
        return Err(EngineError::msg(format!("{kind} ({}): {detail}", status.as_u16())));
    }
    Ok(body)
}

fn urlencoding_token(token: &str) -> String {
    token
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}
