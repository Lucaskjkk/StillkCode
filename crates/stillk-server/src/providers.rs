use std::time::Duration;

use serde_json::{json, Value};
use stillk_engine::store::ProviderAuth;
use stillk_engine::{EngineError, Result};

pub fn catalog() -> Value {
    json!([
        { "kind": "openai", "name": "OpenAI", "base_url": "https://api.openai.com/v1", "protocol": "openai", "model": "gpt-4.1-mini" },
        { "kind": "anthropic", "name": "Anthropic", "base_url": "https://api.anthropic.com", "protocol": "anthropic", "model": "claude-sonnet-4-5" },
        { "kind": "grok", "name": "Grok", "base_url": "https://api.x.ai/v1", "protocol": "openai", "model": "grok-4" },
        { "kind": "opencode", "name": "OpenCode", "base_url": "https://opencode.ai/inference/openai/v1", "protocol": "openai", "model": "glm-5.3" },
        { "kind": "openrouter", "name": "OpenRouter", "base_url": "https://openrouter.ai/api/v1", "protocol": "openai", "model": "openai/gpt-4.1-mini" },
        { "kind": "groq", "name": "Groq", "base_url": "https://api.groq.com/openai/v1", "protocol": "openai", "model": "llama-3.3-70b-versatile" },
        { "kind": "ollama", "name": "Ollama", "base_url": "http://127.0.0.1:11434/v1", "protocol": "openai", "model": "llama3.2" },
        { "kind": "gemini", "name": "Gemini", "base_url": "https://generativelanguage.googleapis.com/v1beta/openai", "protocol": "openai", "model": "gemini-2.5-flash" },
        { "kind": "custom", "name": "Custom", "base_url": "", "protocol": "openai", "model": "" }
    ])
}

pub async fn check(provider: &ProviderAuth) -> Result<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| EngineError::msg("não foi possível verificar o provider"))?;
    let base = provider.base_url.trim().trim_end_matches('/');
    let url = if provider.protocol == "anthropic" {
        if base.ends_with("/v1") {
            format!("{base}/models")
        } else {
            format!("{base}/v1/models")
        }
    } else if base.ends_with("/models") {
        base.to_string()
    } else {
        format!("{base}/models")
    };
    let mut request = client.get(&url);
    if provider.protocol == "anthropic" {
        request = request.header("anthropic-version", "2023-06-01");
        if !provider.api_key.is_empty() {
            request = request.header("x-api-key", &provider.api_key);
        }
    } else if !provider.api_key.is_empty() {
        request = request.bearer_auth(&provider.api_key);
    }
    let response = request
        .send()
        .await
        .map_err(|_| EngineError::msg(format!("{} não respondeu", provider.name)))?;
    if response.status().is_success() {
        Ok("connected".into())
    } else {
        Err(EngineError::msg(format!(
            "{} recusou a verificação ({})",
            provider.name,
            response.status().as_u16()
        )))
    }
}

pub struct Completion {
    pub text: String,
    pub tokens: i64,
    pub limit: Option<i64>,
    pub remaining: Option<i64>,
}

#[derive(Clone)]
pub struct ChatTurn {
    pub role: String,
    pub text: String,
}

pub async fn complete(provider: &ProviderAuth, messages: &[ChatTurn]) -> Result<Completion> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|err| EngineError::msg(err.to_string()))?;
    if provider.protocol == "anthropic" {
        complete_anthropic(&client, provider, messages).await
    } else {
        complete_openai(&client, provider, messages).await
    }
}

pub fn provider_ready(kind: &str, base_url: &str, has_key: bool, enabled: bool) -> bool {
    if !enabled {
        return false;
    }
    if has_key || kind == "ollama" {
        return true;
    }
    let url = base_url.to_ascii_lowercase();
    url.contains("127.0.0.1") || url.contains("localhost")
}

pub async fn remote_usage(provider: &ProviderAuth) -> Option<(i64, i64)> {
    if provider.kind != "openrouter" || provider.api_key.is_empty() {
        return None;
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .ok()?;
    let response = client
        .get("https://openrouter.ai/api/v1/key")
        .bearer_auth(&provider.api_key)
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body: Value = response.json().await.ok()?;
    let usage = body.pointer("/data/usage").and_then(Value::as_f64)?;
    let limit = body.pointer("/data/limit").and_then(Value::as_f64)?;
    if limit <= 0.0 {
        return None;
    }
    Some((
        (usage * 1000.0).round() as i64,
        (limit * 1000.0).round() as i64,
    ))
}

async fn complete_openai(
    client: &reqwest::Client,
    provider: &ProviderAuth,
    messages: &[ChatTurn],
) -> Result<Completion> {
    let url = join_endpoint(&provider.base_url, "chat/completions");
    let payload: Vec<Value> = messages
        .iter()
        .map(|message| json!({ "role": message.role, "content": message.text }))
        .collect();
    let mut request = client.post(&url).json(&json!({
        "model": provider.model,
        "messages": payload,
    }));
    if !provider.api_key.is_empty() {
        request = request.bearer_auth(&provider.api_key);
    }
    let response = request
        .send()
        .await
        .map_err(|_| EngineError::msg(format!("falha ao chamar {}", provider.name)))?;
    let status = response.status();
    let (limit, remaining) = token_quota(response.headers());
    let body: Value = response
        .json()
        .await
        .map_err(|_| EngineError::msg(format!("{} respondeu de forma inválida", provider.name)))?;
    if !status.is_success() {
        return Err(EngineError::msg(provider_error(
            &provider.name,
            status.as_u16(),
            &body,
        )));
    }
    let text = body
        .pointer("/choices/0/message/content")
        .and_then(text_content)
        .ok_or_else(|| EngineError::msg(format!("{} não devolveu texto", provider.name)))?;
    Ok(Completion {
        text,
        tokens: body
            .pointer("/usage/total_tokens")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        limit,
        remaining,
    })
}

async fn complete_anthropic(
    client: &reqwest::Client,
    provider: &ProviderAuth,
    messages: &[ChatTurn],
) -> Result<Completion> {
    let url = join_endpoint(&provider.base_url, "v1/messages");
    let system = messages
        .iter()
        .filter(|message| message.role == "system")
        .map(|message| message.text.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    let payload: Vec<Value> = messages
        .iter()
        .filter(|message| message.role != "system")
        .map(|message| json!({ "role": message.role, "content": message.text }))
        .collect();
    let mut request = client
        .post(&url)
        .header("anthropic-version", "2023-06-01")
        .json(&json!({
            "model": provider.model,
            "max_tokens": 4096,
            "system": system,
            "messages": payload,
        }));
    if !provider.api_key.is_empty() {
        request = request.header("x-api-key", &provider.api_key);
    }
    let response = request
        .send()
        .await
        .map_err(|_| EngineError::msg(format!("falha ao chamar {}", provider.name)))?;
    let status = response.status();
    let (limit, remaining) = token_quota(response.headers());
    let body: Value = response
        .json()
        .await
        .map_err(|_| EngineError::msg(format!("{} respondeu de forma inválida", provider.name)))?;
    if !status.is_success() {
        return Err(EngineError::msg(provider_error(
            &provider.name,
            status.as_u16(),
            &body,
        )));
    }
    let text = body
        .pointer("/content/0/text")
        .and_then(|value| value.as_str())
        .map(|value| value.to_string())
        .ok_or_else(|| EngineError::msg(format!("{} não devolveu texto", provider.name)))?;
    let input = body
        .pointer("/usage/input_tokens")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let output = body
        .pointer("/usage/output_tokens")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    Ok(Completion {
        text,
        tokens: input + output,
        limit,
        remaining,
    })
}

fn token_quota(headers: &reqwest::header::HeaderMap) -> (Option<i64>, Option<i64>) {
    let read = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<i64>().ok())
    };
    (
        read("x-ratelimit-limit-tokens").or_else(|| read("anthropic-ratelimit-tokens-limit")),
        read("x-ratelimit-remaining-tokens")
            .or_else(|| read("anthropic-ratelimit-tokens-remaining")),
    )
}

fn join_endpoint(base: &str, suffix: &str) -> String {
    let trimmed = base.trim().trim_end_matches('/');
    if trimmed.ends_with(suffix) {
        trimmed.to_string()
    } else if suffix == "v1/messages" && trimmed.ends_with("/v1") {
        format!("{trimmed}/messages")
    } else {
        format!("{trimmed}/{suffix}")
    }
}

fn text_content(value: &Value) -> Option<String> {
    if let Some(text) = value.as_str() {
        return Some(text.to_string());
    }
    let parts = value.as_array()?;
    let text = parts
        .iter()
        .filter_map(|part| part.get("text").and_then(|item| item.as_str()))
        .collect::<Vec<_>>()
        .join("");
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn provider_error(name: &str, status: u16, body: &Value) -> String {
    let detail = body
        .pointer("/error/message")
        .or_else(|| body.get("error"))
        .and_then(|value| value.as_str())
        .unwrap_or("pedido recusado");
    format!("{name} ({status}): {detail}")
}
