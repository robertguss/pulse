use laravel::model::update;
use tokio::fs;

use crate::agent::guardrails::check_spend_caps;
use crate::agent::llm::{ChatMessage, CompletionRequest, LlmRouter};
use crate::agent::memory::MemoryStore;
use crate::models::{Bot, Message, MessageRole, ProviderKey, ProviderKind, Thread};

pub const TOOL_OUTPUT_OFFLOAD_BYTES: usize = 8_192;
pub const TOOL_OUTPUT_PREVIEW_CHARS: usize = 2_400;
pub const COMPACT_KEEP_RECENT: usize = 6;

pub async fn offload_large_tool_output(
    memory: &MemoryStore,
    bot: &Bot,
    thread_id: i64,
    tool_name: &str,
    tool_call_id: &str,
    output: String,
) -> laravel::Result<String> {
    if output.len() <= TOOL_OUTPUT_OFFLOAD_BYTES {
        return Ok(output);
    }

    let safe_tool = sanitize_filename_part(tool_name, 32);
    let safe_call = sanitize_filename_part(tool_call_id, 24);
    let relative = format!("tool-outputs/t{thread_id}-{safe_tool}-{safe_call}.txt");
    let workspace = memory.bot_workspace_dir(&bot.slug)?;
    let target = workspace.join(&relative);

    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).await?;
    }
    fs::write(&target, output.as_bytes()).await?;

    let preview: String = output.chars().take(TOOL_OUTPUT_PREVIEW_CHARS).collect();
    let has_workspace_read = bot.enabled_builtins().iter().any(|name| name == "workspace_read");
    let hint = if has_workspace_read {
        format!(
            "[Output truncated: {} bytes saved to workspace path '{relative}'. Use workspace_read on '{relative}' if you need the full text.]",
            output.len()
        )
    } else {
        format!(
            "[Output truncated: {} bytes total; showing first {TOOL_OUTPUT_PREVIEW_CHARS} characters.]",
            output.len()
        )
    };

    Ok(format!("{preview}\n\n{hint}"))
}

pub async fn compact_thread(thread: &mut Thread, bot: &Bot, llm: &LlmRouter) -> laravel::Result<Result<i64, String>> {
    let since_id = thread.compacted_through_message_id.unwrap_or(0);
    let messages = Message::query()
        .filter(Message::thread_id.eq(thread.id) & Message::error_text.is_null() & Message::id.gt(since_id))
        .order_by(Message::id.asc())
        .get()
        .await?;

    if messages.len() <= COMPACT_KEEP_RECENT {
        return Ok(Err(format!(
            "Thread needs more than {COMPACT_KEEP_RECENT} uncompacted messages before compacting."
        )));
    }

    let mut compact_count = messages.len() - COMPACT_KEEP_RECENT;
    while compact_count > 0 && messages[compact_count].role == MessageRole::Tool {
        compact_count -= 1;
    }
    if compact_count > 0 && messages[compact_count - 1].tool_calls_json.is_some() {
        compact_count -= 1;
    }
    if compact_count == 0 {
        return Ok(Err(
            "Not enough complete earlier turns to compact safely yet.".to_owned()
        ));
    }

    let to_compact = &messages[..compact_count];
    let cutoff_id = to_compact.last().map(|msg| msg.id).unwrap_or(since_id);

    if let Err(cap_message) = check_spend_caps().await? {
        return Ok(Err(cap_message));
    }

    let provider_name = thread
        .provider_override
        .clone()
        .unwrap_or_else(|| bot.default_provider.clone());
    let model_name = thread
        .model_override
        .clone()
        .unwrap_or_else(|| bot.default_model.clone());

    let Some(provider_kind) = ProviderKind::from_name(&provider_name) else {
        return Ok(Err(format!("Unsupported provider '{provider_name}'.")));
    };

    let Some(provider_key) = ProviderKey::query()
        .filter(ProviderKey::provider.eq(provider_kind) & ProviderKey::enabled.eq(true))
        .order_by(ProviderKey::id.desc())
        .first()
        .await?
    else {
        return Ok(Err(format!(
            "No enabled API key configured for '{}'.",
            provider_kind.as_str()
        )));
    };

    let mut transcript = String::new();
    if let Some(previous) = thread.compacted_summary.as_deref() {
        transcript.push_str("## Previous Summary\n");
        transcript.push_str(previous);
        transcript.push_str("\n\n");
    }
    transcript.push_str("## Additional Messages To Fold Into Summary\n");
    for msg in to_compact {
        let role = match msg.role {
            MessageRole::User => "User",
            MessageRole::Assistant => "Assistant",
            MessageRole::Tool => "Tool",
        };
        let snippet: String = msg.content_md.chars().take(1500).collect();
        transcript.push_str(&format!("[{role}]: {snippet}\n\n"));
    }

    let request = CompletionRequest {
        provider: provider_kind,
        api_key: provider_key.api_key.as_str().to_owned(),
        base_url: provider_key.base_url.clone(),
        model: model_name,
        system_prompt: "Produce a concise, factual Markdown checkpoint summary of the conversation so the assistant can seamlessly continue without re-reading old turns. Preserve user goals, constraints, decisions, important identifiers/URLs/paths, and open next steps. Be brief and accurate.".to_owned(),
        messages: vec![ChatMessage {
            role: MessageRole::User,
            content: transcript,
            tool_calls: Vec::new(),
            tool_call_id: None,
        }],
        tools: Vec::new(),
        max_tokens: 1024,
    };

    let result = match llm.stream_completion(&request, |_| {}).await {
        Ok(res) => res,
        Err(err) => return Ok(Err(format!("Compaction failed: {err}"))),
    };

    let summary = result.content.trim().to_owned();
    if summary.is_empty() {
        return Ok(Err("Compaction model returned an empty summary.".to_owned()));
    }

    update!(thread {
        compacted_summary: Some(summary),
        compacted_through_message_id: Some(cutoff_id),
    })
    .await?;

    Ok(Ok(cutoff_id))
}

fn sanitize_filename_part(raw: &str, max_len: usize) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(max_len)
        .collect();
    if cleaned.is_empty() { "out".to_owned() } else { cleaned }
}
