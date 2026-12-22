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
        { "kind": "custom", "name": "Personalizado", "base_url": "", "protocol": "openai", "model": "" }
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
        Ok("conectado".into())
    } else {
        Err(EngineError::msg(format!(
            "{} recusou a verificação ({})",
            provider.name,
            response.status().as_u16()
        )))
    }
}

pub async fn complete(provider: &ProviderAuth, prompt: &str) -> Result<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|err| EngineError::msg(err.to_string()))?;
    if provider.protocol == "anthropic" {
        complete_anthropic(&client, provider, prompt).await
    } else {
        complete_openai(&client, provider, prompt).await
    }
}

async fn complete_openai(
    client: &reqwest::Client,
    provider: &ProviderAuth,
    prompt: &str,
) -> Result<String> {
    let url = join_endpoint(&provider.base_url, "chat/completions");
    let mut request = client.post(&url).json(&json!({
        "model": provider.model,
        "messages": [{ "role": "user", "content": prompt }],
    }));
    if !provider.api_key.is_empty() {
        request = request.bearer_auth(&provider.api_key);
    }
    let response = request
        .send()
        .await
        .map_err(|_| EngineError::msg(format!("falha ao chamar {}", provider.name)))?;
    let status = response.status();
    let body: Value = response
        .json()
        .await
        .map_err(|_| EngineError::msg(format!("{} respondeu de forma inválida", provider.name)))?;
    if !status.is_success() {
        return Err(EngineError::msg(provider_error(&provider.name, status.as_u16(), &body)));
    }
    body.pointer("/choices/0/message/content")
        .and_then(text_content)
        .ok_or_else(|| EngineError::msg(format!("{} não devolveu texto", provider.name)))
}

async fn complete_anthropic(
    client: &reqwest::Client,
    provider: &ProviderAuth,
    prompt: &str,
) -> Result<String> {
    let url = join_endpoint(&provider.base_url, "v1/messages");
    let mut request = client
        .post(&url)
        .header("anthropic-version", "2023-06-01")
        .json(&json!({
            "model": provider.model,
            "max_tokens": 1024,
            "messages": [{ "role": "user", "content": prompt }],
        }));
    if !provider.api_key.is_empty() {
        request = request.header("x-api-key", &provider.api_key);
    }
    let response = request
        .send()
        .await
        .map_err(|_| EngineError::msg(format!("falha ao chamar {}", provider.name)))?;
    let status = response.status();
    let body: Value = response
        .json()
        .await
        .map_err(|_| EngineError::msg(format!("{} respondeu de forma inválida", provider.name)))?;
    if !status.is_success() {
        return Err(EngineError::msg(provider_error(&provider.name, status.as_u16(), &body)));
    }
    body.pointer("/content/0/text")
        .and_then(|value| value.as_str())
        .map(|value| value.to_string())
        .ok_or_else(|| EngineError::msg(format!("{} não devolveu texto", provider.name)))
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
