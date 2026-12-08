use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

use crate::agent::pricing::compute_cost_usd_micros;
use crate::models::{MessageRole, ProviderKind};

#[derive(Debug, Error)]
pub enum LlmError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("provider {provider} returned HTTP {status}: {body}")]
    ProviderStatus {
        provider: String,
        status: u16,
        body: String,
    },
    #[error("provider stream error: {0}")]
    Stream(String),
    #[error("custom provider requires a base_url")]
    MissingBaseUrl,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: MessageRole,
    pub content: String,
}

#[derive(Clone, Debug)]
pub struct CompletionRequest {
    pub provider: ProviderKind,
    pub api_key: String,
    pub base_url: Option<String>,
    pub model: String,
    pub system_prompt: String,
    pub messages: Vec<ChatMessage>,
    pub max_tokens: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamUsage {
    pub input_tokens: i64,
    pub cached_tokens: i64,
    pub output_tokens: i64,
    pub reported_cost_usd: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionResult {
    pub content: String,
    pub input_tokens: i64,
    pub cached_tokens: i64,
    pub output_tokens: i64,
    pub cost_usd_micros: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SseDelta {
    pub text: Option<String>,
    pub usage: Option<StreamUsage>,
    pub error: Option<String>,
    pub done: bool,
}

#[derive(Clone)]
pub struct LlmRouter {
    client: Client,
}

impl Default for LlmRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl LlmRouter {
    pub fn new() -> Self {
        Self { client: Client::new() }
    }

    pub async fn stream_completion<F>(
        &self,
        request: &CompletionRequest,
        mut on_delta: F,
    ) -> Result<CompletionResult, LlmError>
    where
        F: FnMut(&str) + Send,
    {
        match request.provider {
            ProviderKind::Openrouter | ProviderKind::Openai | ProviderKind::Custom => {
                self.stream_openai_compatible(request, &mut on_delta).await
            }
            ProviderKind::Anthropic => self.stream_anthropic(request, &mut on_delta).await,
            ProviderKind::Google => self.stream_gemini(request, &mut on_delta).await,
        }
    }

    async fn stream_openai_compatible<F>(
        &self,
        request: &CompletionRequest,
        on_delta: &mut F,
    ) -> Result<CompletionResult, LlmError>
    where
        F: FnMut(&str) + Send,
    {
        let base = match (&request.base_url, request.provider) {
            (Some(url), _) if !url.trim().is_empty() => url.trim_end_matches('/').to_owned(),
            (None, ProviderKind::Openrouter) => "https://openrouter.ai/api/v1".to_owned(),
            (None, ProviderKind::Openai) => "https://api.openai.com/v1".to_owned(),
            (_, ProviderKind::Custom) => return Err(LlmError::MissingBaseUrl),
            _ => unreachable!(),
        };

        let url = format!("{base}/chat/completions");
        let mut messages = Vec::with_capacity(request.messages.len() + 1);
        messages.push(json!({
            "role": "system",
            "content": request.system_prompt,
        }));

        for message in &request.messages {
            let role = match message.role {
                MessageRole::User => "user",
                MessageRole::Assistant => "assistant",
                MessageRole::Tool => "user",
            };
            messages.push(json!({
                "role": role,
                "content": message.content,
            }));
        }

        let payload = json!({
            "model": request.model,
            "messages": messages,
            "max_tokens": request.max_tokens,
            "stream": true,
            "stream_options": { "include_usage": true },
        });

        let mut builder = self.client.post(&url).bearer_auth(&request.api_key).json(&payload);

        if request.provider == ProviderKind::Openrouter {
            builder = builder
                .header("HTTP-Referer", "https://pulse.local")
                .header("X-Title", "Pulse");
        }

        let response = builder.send().await?;
        let response = ensure_success(request.provider, response).await?;

        consume_sse_stream(response, &request.model, parse_openai_sse_data, on_delta).await
    }

    async fn stream_anthropic<F>(
        &self,
        request: &CompletionRequest,
        on_delta: &mut F,
    ) -> Result<CompletionResult, LlmError>
    where
        F: FnMut(&str) + Send,
    {
        let base = request
            .base_url
            .as_deref()
            .filter(|url| !url.trim().is_empty())
            .unwrap_or("https://api.anthropic.com")
            .trim_end_matches('/');

        let url = format!("{base}/v1/messages");
        let messages: Vec<Value> = request
            .messages
            .iter()
            .map(|message| {
                let role = match message.role {
                    MessageRole::User | MessageRole::Tool => "user",
                    MessageRole::Assistant => "assistant",
                };
                json!({ "role": role, "content": message.content })
            })
            .collect();

        let payload = json!({
            "model": request.model,
            "max_tokens": request.max_tokens,
            "stream": true,
            "system": [{
                "type": "text",
                "text": request.system_prompt,
                "cache_control": { "type": "ephemeral" },
            }],
            "messages": messages,
        });

        let response = self
            .client
            .post(&url)
            .header("x-api-key", &request.api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&payload)
            .send()
            .await?;

        let response = ensure_success(request.provider, response).await?;

        consume_sse_stream(response, &request.model, parse_anthropic_sse_data, on_delta).await
    }

    async fn stream_gemini<F>(
        &self,
        request: &CompletionRequest,
        on_delta: &mut F,
    ) -> Result<CompletionResult, LlmError>
    where
        F: FnMut(&str) + Send,
    {
        let base = request
            .base_url
            .as_deref()
            .filter(|url| !url.trim().is_empty())
            .unwrap_or("https://generativelanguage.googleapis.com")
            .trim_end_matches('/');

        let url = format!("{base}/v1beta/models/{}:streamGenerateContent?alt=sse", request.model);

        let contents: Vec<Value> = request
            .messages
            .iter()
            .map(|message| {
                let role = match message.role {
                    MessageRole::User | MessageRole::Tool => "user",
                    MessageRole::Assistant => "model",
                };
                json!({
                    "role": role,
                    "parts": [{ "text": message.content }],
                })
            })
            .collect();

        let payload = json!({
            "systemInstruction": {
                "parts": [{ "text": request.system_prompt }],
            },
            "contents": contents,
            "generationConfig": {
                "maxOutputTokens": request.max_tokens,
            },
        });

        let response = self
            .client
            .post(&url)
            .header("x-goog-api-key", &request.api_key)
            .json(&payload)
            .send()
            .await?;

        let response = ensure_success(request.provider, response).await?;

        consume_sse_stream(response, &request.model, parse_gemini_sse_data, on_delta).await
    }
}

async fn ensure_success(provider: ProviderKind, response: reqwest::Response) -> Result<reqwest::Response, LlmError> {
    if response.status().is_success() {
        return Ok(response);
    }

    let status = response.status().as_u16();
    let body = response.text().await.unwrap_or_default();

    Err(LlmError::ProviderStatus {
        provider: provider.as_str().to_owned(),
        status,
        body: truncate_error(&body, 600),
    })
}

async fn consume_sse_stream<P, F>(
    response: reqwest::Response,
    model: &str,
    parser: P,
    on_delta: &mut F,
) -> Result<CompletionResult, LlmError>
where
    P: Fn(&str) -> SseDelta,
    F: FnMut(&str) + Send,
{
    let mut stream = response.bytes_stream();
    let mut buffer = String::new();
    let mut content = String::new();
    let mut usage = StreamUsage::default();

    while let Some(chunk) = stream.next().await {
        let bytes = chunk?;
        buffer.push_str(&String::from_utf8_lossy(&bytes));

        while let Some(newline_idx) = buffer.find('\n') {
            let line = buffer[..newline_idx].trim_end_matches('\r').to_owned();
            buffer.drain(..=newline_idx);

            let Some(data) = line.strip_prefix("data:").map(str::trim) else {
                continue;
            };

            if data.is_empty() {
                continue;
            }

            let parsed = parser(data);

            if let Some(error) = parsed.error {
                return Err(LlmError::Stream(error));
            }

            if let Some(text) = parsed.text
                && !text.is_empty()
            {
                content.push_str(&text);
                on_delta(&text);
            }

            if let Some(delta_usage) = parsed.usage {
                merge_usage(&mut usage, delta_usage);
            }

            if parsed.done {
                break;
            }
        }
    }

    if let Some(data) = buffer.trim().strip_prefix("data:").map(str::trim)
        && !data.is_empty()
    {
        let parsed = parser(data);
        if let Some(error) = parsed.error {
            return Err(LlmError::Stream(error));
        }
        if let Some(text) = parsed.text
            && !text.is_empty()
        {
            content.push_str(&text);
            on_delta(&text);
        }
        if let Some(delta_usage) = parsed.usage {
            merge_usage(&mut usage, delta_usage);
        }
    }

    let cost_usd_micros = compute_cost_usd_micros(
        model,
        usage.input_tokens,
        usage.cached_tokens,
        usage.output_tokens,
        usage.reported_cost_usd,
    );

    Ok(CompletionResult {
        content,
        input_tokens: usage.input_tokens,
        cached_tokens: usage.cached_tokens,
        output_tokens: usage.output_tokens,
        cost_usd_micros,
    })
}

fn merge_usage(target: &mut StreamUsage, incoming: StreamUsage) {
    if incoming.input_tokens > 0 {
        target.input_tokens = incoming.input_tokens;
    }
    if incoming.cached_tokens > 0 {
        target.cached_tokens = incoming.cached_tokens;
    }
    if incoming.output_tokens > 0 {
        target.output_tokens = incoming.output_tokens;
    }
    if incoming.reported_cost_usd.is_some() {
        target.reported_cost_usd = incoming.reported_cost_usd;
    }
}

pub fn parse_openai_sse_data(data: &str) -> SseDelta {
    if data == "[DONE]" {
        return SseDelta {
            done: true,
            ..Default::default()
        };
    }

    let Ok(json) = serde_json::from_str::<Value>(data) else {
        return SseDelta::default();
    };

    if let Some(message) = json.get("error").and_then(|e| e.get("message").and_then(Value::as_str)) {
        return SseDelta {
            error: Some(message.to_owned()),
            ..Default::default()
        };
    }

    let text = json
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("delta"))
        .and_then(|delta| delta.get("content"))
        .and_then(Value::as_str)
        .map(str::to_owned);

    let usage = json.get("usage").map(|u| StreamUsage {
        input_tokens: u.get("prompt_tokens").and_then(Value::as_i64).unwrap_or(0),
        cached_tokens: u
            .get("prompt_tokens_details")
            .and_then(|d| d.get("cached_tokens"))
            .and_then(Value::as_i64)
            .unwrap_or(0),
        output_tokens: u.get("completion_tokens").and_then(Value::as_i64).unwrap_or(0),
        reported_cost_usd: u.get("cost").and_then(Value::as_f64),
    });

    SseDelta {
        text,
        usage,
        error: None,
        done: false,
    }
}

pub fn parse_anthropic_sse_data(data: &str) -> SseDelta {
    let Ok(json) = serde_json::from_str::<Value>(data) else {
        return SseDelta::default();
    };

    let event_type = json.get("type").and_then(Value::as_str).unwrap_or("");

    match event_type {
        "message_start" => {
            let usage = json.get("message").and_then(|m| m.get("usage")).map(|u| StreamUsage {
                input_tokens: u.get("input_tokens").and_then(Value::as_i64).unwrap_or(0)
                    + u.get("cache_read_input_tokens").and_then(Value::as_i64).unwrap_or(0),
                cached_tokens: u.get("cache_read_input_tokens").and_then(Value::as_i64).unwrap_or(0),
                output_tokens: u.get("output_tokens").and_then(Value::as_i64).unwrap_or(0),
                reported_cost_usd: None,
            });

            SseDelta {
                usage,
                ..Default::default()
            }
        }
        "content_block_delta" => {
            let text = json
                .get("delta")
                .filter(|d| d.get("type").and_then(Value::as_str) == Some("text_delta"))
                .and_then(|d| d.get("text"))
                .and_then(Value::as_str)
                .map(str::to_owned);

            SseDelta {
                text,
                ..Default::default()
            }
        }
        "message_delta" => {
            let usage = json.get("usage").map(|u| StreamUsage {
                input_tokens: 0,
                cached_tokens: 0,
                output_tokens: u.get("output_tokens").and_then(Value::as_i64).unwrap_or(0),
                reported_cost_usd: None,
            });

            SseDelta {
                usage,
                ..Default::default()
            }
        }
        "message_stop" => SseDelta {
            done: true,
            ..Default::default()
        },
        "error" => {
            let message = json
                .get("error")
                .and_then(|e| e.get("message").and_then(Value::as_str))
                .unwrap_or("Anthropic stream error")
                .to_owned();

            SseDelta {
                error: Some(message),
                ..Default::default()
            }
        }
        _ => SseDelta::default(),
    }
}

pub fn parse_gemini_sse_data(data: &str) -> SseDelta {
    let Ok(json) = serde_json::from_str::<Value>(data) else {
        return SseDelta::default();
    };

    if let Some(message) = json.get("error").and_then(|e| e.get("message").and_then(Value::as_str)) {
        return SseDelta {
            error: Some(message.to_owned()),
            ..Default::default()
        };
    }

    let text = json
        .get("candidates")
        .and_then(Value::as_array)
        .and_then(|candidates| candidates.first())
        .and_then(|candidate| candidate.get("content"))
        .and_then(|content| content.get("parts"))
        .and_then(Value::as_array)
        .map(|parts| {
            parts
                .iter()
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .collect::<String>()
        })
        .filter(|value| !value.is_empty());

    let usage = json.get("usageMetadata").map(|u| StreamUsage {
        input_tokens: u.get("promptTokenCount").and_then(Value::as_i64).unwrap_or(0),
        cached_tokens: u.get("cachedContentTokenCount").and_then(Value::as_i64).unwrap_or(0),
        output_tokens: u.get("candidatesTokenCount").and_then(Value::as_i64).unwrap_or(0),
        reported_cost_usd: None,
    });

    SseDelta {
        text,
        usage,
        error: None,
        done: false,
    }
}

fn truncate_error(input: &str, max_chars: usize) -> String {
    let trimmed = input.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_owned();
    }

    let mut out: String = trimmed.chars().take(max_chars).collect();
    out.push_str("...");
    out
}
