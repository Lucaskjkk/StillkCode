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
            let count = body.get("count").and_then(Value::as_u64).unwrap_or(0);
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
                        private: item
                            .get("private")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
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
                        private: item
                            .get("is_private")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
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
            for project in projects
                .get("value")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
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
                for item in body
                    .get("value")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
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

#[derive(Debug, Clone, Serialize)]
pub struct RepoItem {
    pub id: String,
    pub title: String,
    pub number: i64,
    pub state: String,
    pub url: String,
    pub repo: String,
    pub host: String,
    pub kind: String,
    pub author: String,
    pub updated_at: String,
}

pub async fn list_pulls(host: &RepoHostAuth) -> Result<Vec<RepoItem>> {
    list_items(host, true).await
}

pub async fn list_issues(host: &RepoHostAuth) -> Result<Vec<RepoItem>> {
    list_items(host, false).await
}

async fn list_items(host: &RepoHostAuth, pulls: bool) -> Result<Vec<RepoItem>> {
    let client = client()?;
    let base = host.base_url.trim_end_matches('/');
    match host.kind.as_str() {
        "github" => {
            let query = if pulls {
                format!("is:pr author:{}", host.account)
            } else {
                format!("is:issue involves:{}", host.account)
            };
            let body = get_json(
                &client,
                &format!(
                    "{base}/search/issues?q={}&per_page=50&sort=updated",
                    urlencoding_token(&query)
                ),
                &host.token,
                "github",
            )
            .await?;
            Ok(body
                .get("items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|item| github_item(item, host))
                .collect())
        }
        "gitlab" => {
            let path = if pulls { "merge_requests" } else { "issues" };
            let scope = if pulls { "created_by_me" } else { "all" };
            let body = get_json(
                &client,
                &format!("{base}/api/v4/{path}?scope={scope}&per_page=50&order_by=updated_at"),
                &host.token,
                "gitlab",
            )
            .await?;
            Ok(body
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|item| {
                    Some(RepoItem {
                        id: item.get("id")?.to_string(),
                        title: item.get("title")?.as_str()?.to_string(),
                        number: item.get("iid").and_then(Value::as_i64).unwrap_or(0),
                        state: item
                            .get("state")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        url: item
                            .get("web_url")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        repo: item
                            .get("references")
                            .and_then(|value| value.get("full"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        host: host.name.clone(),
                        kind: host.kind.clone(),
                        author: item
                            .pointer("/author/username")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        updated_at: item
                            .get("updated_at")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    })
                })
                .collect())
        }
        "bitbucket" if pulls => {
            let account = urlencoding_token(&host.account);
            let body = get_json(
                &client,
                &format!(
                    "{base}/pullrequests/{account}?pagelen=50&state=OPEN&state=MERGED&state=DECLINED&state=SUPERSEDED"
                ),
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
                    let title = item.get("title")?.as_str()?.to_string();
                    let number = item.get("id").and_then(Value::as_i64).unwrap_or(0);
                    let repo = item
                        .pointer("/destination/repository/full_name")
                        .or_else(|| item.pointer("/source/repository/full_name"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    Some(RepoItem {
                        id: format!("{repo}:{number}"),
                        title,
                        number,
                        state: item
                            .get("state")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        url: item
                            .pointer("/links/html/href")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        repo,
                        host: host.name.clone(),
                        kind: host.kind.clone(),
                        author: item
                            .pointer("/author/display_name")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        updated_at: item
                            .get("updated_on")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    })
                })
                .collect())
        }
        "bitbucket" => {
            let repos = list_repos(host).await?;
            let mut items = Vec::new();
            for repo in repos.into_iter().take(12) {
                let Ok(body) = get_json(
                    &client,
                    &format!("{base}/repositories/{}/issues?pagelen=20", repo.full_name),
                    &host.token,
                    "bitbucket",
                )
                .await
                else {
                    continue;
                };
                for item in body
                    .get("values")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let Some(title) = item.get("title").and_then(Value::as_str) else {
                        continue;
                    };
                    items.push(RepoItem {
                        id: format!(
                            "{}:{}",
                            repo.full_name,
                            item.get("id")
                                .map(|value| value.to_string())
                                .unwrap_or_default()
                        ),
                        title: title.to_string(),
                        number: item.get("id").and_then(Value::as_i64).unwrap_or(0),
                        state: item
                            .get("state")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        url: item
                            .pointer("/links/html/href")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        repo: repo.full_name.clone(),
                        host: host.name.clone(),
                        kind: host.kind.clone(),
                        author: item
                            .pointer("/author/display_name")
                            .or_else(|| item.pointer("/reporter/display_name"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        updated_at: item
                            .get("updated_on")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    });
                }
            }
            Ok(items)
        }
        "azure" if pulls => {
            let repos = list_repos(host).await?;
            let mut items = Vec::new();
            for repo in repos.into_iter().take(12) {
                let Some((project, name)) = repo.full_name.split_once('/') else {
                    continue;
                };
                let Ok(body) = get_json(
                    &client,
                    &format!(
                        "{base}/{project}/_apis/git/repositories/{name}/pullrequests?searchCriteria.status=all&api-version=7.1"
                    ),
                    &host.token,
                    "azure",
                )
                .await
                else {
                    continue;
                };
                for item in body
                    .get("value")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let Some(title) = item.get("title").and_then(Value::as_str) else {
                        continue;
                    };
                    let number = item
                        .get("pullRequestId")
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    items.push(RepoItem {
                        id: format!("{}:{number}", repo.full_name),
                        title: title.to_string(),
                        number,
                        state: item
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        url: item
                            .get("url")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        repo: repo.full_name.clone(),
                        host: host.name.clone(),
                        kind: host.kind.clone(),
                        author: item
                            .pointer("/createdBy/displayName")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        updated_at: item
                            .get("creationDate")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    });
                }
            }
            Ok(items)
        }
        "azure" => Ok(Vec::new()),
        _ => Err(EngineError::msg("tipo de repositório não suportado")),
    }
}

fn github_item(item: &Value, host: &RepoHostAuth) -> Option<RepoItem> {
    let url = item
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let repo = url
        .trim_start_matches("https://github.com/")
        .split("/pull/")
        .next()
        .and_then(|value| value.split("/issues/").next())
        .unwrap_or("")
        .to_string();
    Some(RepoItem {
        id: item.get("id")?.to_string(),
        title: item.get("title")?.as_str()?.to_string(),
        number: item.get("number").and_then(Value::as_i64).unwrap_or(0),
        state: item
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        url,
        repo,
        host: host.name.clone(),
        kind: host.kind.clone(),
        author: item
            .pointer("/user/login")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        updated_at: item
            .get("updated_at")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    })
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

async fn get_json(client: &reqwest::Client, url: &str, token: &str, kind: &str) -> Result<Value> {
    let mut request = client.get(url);
    request = match kind {
        "gitlab" => request.header("PRIVATE-TOKEN", token).bearer_auth(token),
        "azure" => request.bearer_auth(token),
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
    let mut status = response.status();
    let mut body: Value = response.json().await.unwrap_or(Value::Null);
    if kind == "azure" && status.as_u16() == 401 {
        let retry = client
            .get(url)
            .basic_auth("", Some(token))
            .send()
            .await
            .map_err(|_| EngineError::msg("falha ao conectar no serviço de repositório"))?;
        status = retry.status();
        body = retry.json().await.unwrap_or(Value::Null);
    }
    if !status.is_success() {
        let detail = body
            .get("message")
            .or_else(|| body.pointer("/error/message"))
            .and_then(Value::as_str)
            .unwrap_or("credencial recusada");
        return Err(EngineError::msg(format!(
            "{kind} ({}): {detail}",
            status.as_u16()
        )));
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
