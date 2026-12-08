use std::collections::BTreeMap;

use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

use crate::agent::pricing::compute_cost_usd_micros;
use crate::agent::tools::{ToolCallRequest, ToolDefinition};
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: MessageRole,
    pub content: String,
    #[serde(default)]
    pub tool_calls: Vec<ToolCallRequest>,
    pub tool_call_id: Option<String>,
}

impl ChatMessage {
    pub fn text(role: MessageRole, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompletionRequest {
    pub provider: ProviderKind,
    pub api_key: String,
    pub base_url: Option<String>,
    pub model: String,
    pub system_prompt: String,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolDefinition>,
    pub max_tokens: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamUsage {
    pub input_tokens: i64,
    pub cached_tokens: i64,
    pub output_tokens: i64,
    pub reported_cost_usd: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompletionResult {
    pub content: String,
    pub tool_calls: Vec<ToolCallRequest>,
    pub input_tokens: i64,
    pub cached_tokens: i64,
    pub output_tokens: i64,
    pub cost_usd_micros: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartialToolCallDelta {
    pub index: usize,
    pub id: Option<String>,
    pub name: Option<String>,
    pub arguments_delta: Option<String>,
    pub arguments_value: Option<Value>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SseDelta {
    pub text: Option<String>,
    pub tool_deltas: Vec<PartialToolCallDelta>,
    pub usage: Option<StreamUsage>,
    pub error: Option<String>,
    pub done: bool,
}

#[derive(Default)]
struct PendingToolCall {
    id: String,
    name: String,
    arguments_raw: String,
    arguments_value: Option<Value>,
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
            match message.role {
                MessageRole::User => {
                    messages.push(json!({ "role": "user", "content": message.content }));
                }
                MessageRole::Assistant => {
                    if message.tool_calls.is_empty() {
                        messages.push(json!({ "role": "assistant", "content": message.content }));
                    } else {
                        let calls: Vec<Value> = message
                            .tool_calls
                            .iter()
                            .map(|call| {
                                json!({
                                    "id": call.id,
                                    "type": "function",
                                    "function": {
                                        "name": call.name,
                                        "arguments": call.arguments.to_string(),
                                    }
                                })
                            })
                            .collect();
                        messages.push(json!({
                            "role": "assistant",
                            "content": if message.content.is_empty() { Value::Null } else { Value::String(message.content.clone()) },
                            "tool_calls": calls,
                        }));
                    }
                }
                MessageRole::Tool => {
                    messages.push(json!({
                        "role": "tool",
                        "tool_call_id": message.tool_call_id.clone().unwrap_or_else(|| "tool".to_owned()),
                        "content": message.content,
                    }));
                }
            }
        }

        let mut payload = json!({
            "model": request.model,
            "messages": messages,
            "max_tokens": request.max_tokens,
            "stream": true,
            "stream_options": { "include_usage": true },
        });

        if !request.tools.is_empty() {
            let tools: Vec<Value> = request
                .tools
                .iter()
                .map(|tool| {
                    json!({
                        "type": "function",
                        "function": {
                            "name": tool.name,
                            "description": tool.description,
                            "parameters": tool.input_schema,
                        }
                    })
                })
                .collect();
            payload["tools"] = Value::Array(tools);
        }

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
            .map(|message| match message.role {
                MessageRole::User => json!({ "role": "user", "content": message.content }),
                MessageRole::Assistant => {
                    if message.tool_calls.is_empty() {
                        json!({ "role": "assistant", "content": message.content })
                    } else {
                        let mut blocks = Vec::new();
                        if !message.content.is_empty() {
                            blocks.push(json!({ "type": "text", "text": message.content }));
                        }
                        for call in &message.tool_calls {
                            blocks.push(json!({
                                "type": "tool_use",
                                "id": call.id,
                                "name": call.name,
                                "input": call.arguments,
                            }));
                        }
                        json!({ "role": "assistant", "content": blocks })
                    }
                }
                MessageRole::Tool => json!({
                    "role": "user",
                    "content": [{
                        "type": "tool_result",
                        "tool_use_id": message.tool_call_id.clone().unwrap_or_else(|| "tool".to_owned()),
                        "content": message.content,
                    }]
                }),
            })
            .collect();

        let mut payload = json!({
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

        if !request.tools.is_empty() {
            let tools: Vec<Value> = request
                .tools
                .iter()
                .map(|tool| {
                    json!({
                        "name": tool.name,
                        "description": tool.description,
                        "input_schema": tool.input_schema,
                    })
                })
                .collect();
            payload["tools"] = Value::Array(tools);
        }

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
            .map(|message| match message.role {
                MessageRole::User => json!({
                    "role": "user",
                    "parts": [{ "text": message.content }],
                }),
                MessageRole::Assistant => {
                    let mut parts = Vec::new();
                    if !message.content.is_empty() {
                        parts.push(json!({ "text": message.content }));
                    }
                    for call in &message.tool_calls {
                        parts.push(json!({
                            "functionCall": {
                                "name": call.name,
                                "args": call.arguments,
                            }
                        }));
                    }
                    json!({ "role": "model", "parts": parts })
                }
                MessageRole::Tool => json!({
                    "role": "user",
                    "parts": [{
                        "functionResponse": {
                            "name": message.tool_call_id.clone().unwrap_or_else(|| "tool".to_owned()),
                            "response": { "output": message.content },
                        }
                    }]
                }),
            })
            .collect();

        let mut payload = json!({
            "systemInstruction": {
                "parts": [{ "text": request.system_prompt }],
            },
            "contents": contents,
            "generationConfig": {
                "maxOutputTokens": request.max_tokens,
            },
        });

        if !request.tools.is_empty() {
            let decls: Vec<Value> = request
                .tools
                .iter()
                .map(|tool| {
                    json!({
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool.input_schema,
                    })
                })
                .collect();
            payload["tools"] = json!([{ "functionDeclarations": decls }]);
        }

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
    let mut pending_calls: BTreeMap<usize, PendingToolCall> = BTreeMap::new();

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
            if apply_sse_delta(parsed, &mut content, &mut pending_calls, &mut usage, on_delta)? {
                break;
            }
        }
    }

    if let Some(data) = buffer.trim().strip_prefix("data:").map(str::trim)
        && !data.is_empty()
    {
        let parsed = parser(data);
        let _ = apply_sse_delta(parsed, &mut content, &mut pending_calls, &mut usage, on_delta)?;
    }

    let tool_calls = finalize_tool_calls(pending_calls);
    let cost_usd_micros = compute_cost_usd_micros(
        model,
        usage.input_tokens,
        usage.cached_tokens,
        usage.output_tokens,
        usage.reported_cost_usd,
    );

    Ok(CompletionResult {
        content,
        tool_calls,
        input_tokens: usage.input_tokens,
        cached_tokens: usage.cached_tokens,
        output_tokens: usage.output_tokens,
        cost_usd_micros,
    })
}

fn apply_sse_delta<F>(
    parsed: SseDelta,
    content: &mut String,
    pending_calls: &mut BTreeMap<usize, PendingToolCall>,
    usage: &mut StreamUsage,
    on_delta: &mut F,
) -> Result<bool, LlmError>
where
    F: FnMut(&str) + Send,
{
    if let Some(error) = parsed.error {
        return Err(LlmError::Stream(error));
    }

    if let Some(text) = parsed.text
        && !text.is_empty()
    {
        content.push_str(&text);
        on_delta(&text);
    }

    for delta in parsed.tool_deltas {
        let entry = pending_calls.entry(delta.index).or_default();
        if let Some(id) = delta.id
            && !id.is_empty()
        {
            entry.id = id;
        }
        if let Some(name) = delta.name
            && !name.is_empty()
        {
            entry.name.push_str(&name);
        }
        if let Some(args) = delta.arguments_delta {
            entry.arguments_raw.push_str(&args);
        }
        if let Some(value) = delta.arguments_value {
            entry.arguments_value = Some(value);
        }
    }

    if let Some(delta_usage) = parsed.usage {
        merge_usage(usage, delta_usage);
    }

    Ok(parsed.done)
}

fn finalize_tool_calls(pending: BTreeMap<usize, PendingToolCall>) -> Vec<ToolCallRequest> {
    pending
        .into_iter()
        .filter_map(|(idx, call)| {
            if call.name.is_empty() {
                return None;
            }
            let id = if call.id.is_empty() {
                format!("call_{idx}")
            } else {
                call.id
            };
            let arguments = call.arguments_value.unwrap_or_else(|| {
                let raw = call.arguments_raw.trim();
                if raw.is_empty() {
                    json!({})
                } else {
                    serde_json::from_str(raw).unwrap_or_else(|_| json!({ "raw": raw }))
                }
            });
            Some(ToolCallRequest {
                id,
                name: call.name,
                arguments,
            })
        })
        .collect()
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

    let delta = json
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("delta"));

    let text = delta
        .and_then(|d| d.get("content"))
        .and_then(Value::as_str)
        .map(str::to_owned);

    let tool_deltas = delta
        .and_then(|d| d.get("tool_calls"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .enumerate()
                .map(|(fallback_idx, item)| {
                    let index = item
                        .get("index")
                        .and_then(Value::as_u64)
                        .map(|n| n as usize)
                        .unwrap_or(fallback_idx);
                    let id = item.get("id").and_then(Value::as_str).map(str::to_owned);
                    let function = item.get("function");
                    let name = function
                        .and_then(|f| f.get("name"))
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    let arguments_delta = function
                        .and_then(|f| f.get("arguments"))
                        .and_then(Value::as_str)
                        .map(str::to_owned);

                    PartialToolCallDelta {
                        index,
                        id,
                        name,
                        arguments_delta,
                        arguments_value: None,
                    }
                })
                .collect()
        })
        .unwrap_or_default();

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
        tool_deltas,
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
        "content_block_start" => {
            let block = json.get("content_block");
            if block.and_then(|b| b.get("type")).and_then(Value::as_str) == Some("tool_use") {
                let index = json.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let id = block
                    .and_then(|b| b.get("id"))
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let name = block
                    .and_then(|b| b.get("name"))
                    .and_then(Value::as_str)
                    .map(str::to_owned);

                return SseDelta {
                    tool_deltas: vec![PartialToolCallDelta {
                        index,
                        id,
                        name,
                        arguments_delta: None,
                        arguments_value: None,
                    }],
                    ..Default::default()
                };
            }
            SseDelta::default()
        }
        "content_block_delta" => {
            let delta = json.get("delta");
            let delta_type = delta.and_then(|d| d.get("type")).and_then(Value::as_str).unwrap_or("");

            match delta_type {
                "text_delta" => SseDelta {
                    text: delta
                        .and_then(|d| d.get("text"))
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    ..Default::default()
                },
                "input_json_delta" => {
                    let index = json.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                    let partial = delta
                        .and_then(|d| d.get("partial_json"))
                        .and_then(Value::as_str)
                        .map(str::to_owned);

                    SseDelta {
                        tool_deltas: vec![PartialToolCallDelta {
                            index,
                            id: None,
                            name: None,
                            arguments_delta: partial,
                            arguments_value: None,
                        }],
                        ..Default::default()
                    }
                }
                _ => SseDelta::default(),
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

    let parts = json
        .get("candidates")
        .and_then(Value::as_array)
        .and_then(|candidates| candidates.first())
        .and_then(|candidate| candidate.get("content"))
        .and_then(|content| content.get("parts"))
        .and_then(Value::as_array);

    let text = parts
        .map(|items| {
            items
                .iter()
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .collect::<String>()
        })
        .filter(|value| !value.is_empty());

    let tool_deltas = parts
        .map(|items| {
            items
                .iter()
                .enumerate()
                .filter_map(|(idx, part)| {
                    let fc = part.get("functionCall")?;
                    let name = fc.get("name").and_then(Value::as_str)?.to_owned();
                    let args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
                    Some(PartialToolCallDelta {
                        index: idx,
                        id: Some(format!("gemini_{idx}_{name}")),
                        name: Some(name),
                        arguments_delta: None,
                        arguments_value: Some(args),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let usage = json.get("usageMetadata").map(|u| StreamUsage {
        input_tokens: u.get("promptTokenCount").and_then(Value::as_i64).unwrap_or(0),
        cached_tokens: u.get("cachedContentTokenCount").and_then(Value::as_i64).unwrap_or(0),
        output_tokens: u.get("candidatesTokenCount").and_then(Value::as_i64).unwrap_or(0),
        reported_cost_usd: None,
    });

    SseDelta {
        text,
        tool_deltas,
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
