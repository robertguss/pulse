use std::time::Duration;

use laravel::container::Inject;
use laravel::model::{create, update};
use laravel::queue::{Queueable, job};
use tokio::sync::mpsc;

use crate::agent::llm::{ChatMessage, CompletionRequest, LlmRouter};
use crate::agent::memory::{MemoryStore, build_system_prompt};
use crate::events::{ThreadCompleted, ThreadDelta, ThreadFailed};
use crate::models::{Bot, Message, MessageRole, ProviderKey, ProviderKind, Thread, ThreadStatus};

#[derive(Queueable)]
pub struct RunChatTurn {
    pub thread_id: i64,
}

#[job(tries = 1)]
impl RunChatTurn {
    pub async fn handle(self, llm: Inject<LlmRouter>, memory: Inject<MemoryStore>) -> laravel::Result<()> {
        let mut thread = Thread::find_or_fail(self.thread_id).await?;
        let bot = Bot::find_or_fail(thread.bot_id).await?;

        update!(thread {
            status: ThreadStatus::Running,
        })
        .await?;

        let provider_name = thread
            .provider_override
            .clone()
            .unwrap_or_else(|| bot.default_provider.clone());
        let model_name = thread
            .model_override
            .clone()
            .unwrap_or_else(|| bot.default_model.clone());

        let Some(provider_kind) = ProviderKind::from_name(&provider_name) else {
            return record_failure(
                &mut thread,
                &bot,
                &provider_name,
                &model_name,
                format!("Unsupported provider '{provider_name}'."),
            )
            .await;
        };

        let key = ProviderKey::query()
            .filter(ProviderKey::provider.eq(provider_kind) & ProviderKey::enabled.eq(true))
            .order_by(ProviderKey::id.desc())
            .first()
            .await?;

        let Some(provider_key) = key else {
            return record_failure(
                &mut thread,
                &bot,
                provider_kind.as_str(),
                &model_name,
                format!(
                    "No enabled API key configured for '{}'. Add one in Providers & Spend.",
                    provider_kind.as_str()
                ),
            )
            .await;
        };

        let user_md = memory.read_user_md().await?;
        let bot_memory = memory
            .read_bot_memory(&bot.slug, &bot.name, bot.description.as_deref())
            .await?;

        let system_prompt = build_system_prompt(&bot.name, &user_md, &bot_memory.soul_md, &bot_memory.memory_md);

        let history = Message::query()
            .filter(Message::thread_id.eq(thread.id) & Message::error_text.is_null())
            .order_by(Message::id.asc())
            .get()
            .await?;

        let chat_messages: Vec<ChatMessage> = history
            .into_iter()
            .map(|msg| ChatMessage {
                role: msg.role,
                content: msg.content_md,
            })
            .collect();

        let request = CompletionRequest {
            provider: provider_kind,
            api_key: provider_key.api_key.as_str().to_owned(),
            base_url: provider_key.base_url.clone(),
            model: model_name.clone(),
            system_prompt,
            messages: chat_messages,
            max_tokens: 4096,
        };

        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        let thread_id = thread.id;
        let bot_id = bot.id;

        let stream_fut = async {
            let result = llm
                .stream_completion(&request, |chunk| {
                    let _ = tx.send(chunk.to_owned());
                })
                .await;
            drop(tx);
            result
        };

        let broadcast_fut = async {
            let mut pending = String::new();
            let mut ticker = tokio::time::interval(Duration::from_millis(40));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            loop {
                tokio::select! {
                    maybe_chunk = rx.recv() => {
                        match maybe_chunk {
                            Some(chunk) => {
                                pending.push_str(&chunk);
                                if pending.len() >= 64 {
                                    flush_delta(thread_id, bot_id, &mut pending).await;
                                }
                            }
                            None => {
                                flush_delta(thread_id, bot_id, &mut pending).await;
                                break;
                            }
                        }
                    }
                    _ = ticker.tick() => {
                        flush_delta(thread_id, bot_id, &mut pending).await;
                    }
                }
            }
        };

        let (completion_result, ()) = tokio::join!(stream_fut, broadcast_fut);

        match completion_result {
            Ok(result) => {
                let saved = create!(Message {
                    thread_id: thread.id,
                    role: MessageRole::Assistant,
                    content_md: result.content,
                    provider: Some(provider_kind.as_str().to_owned()),
                    model: Some(model_name),
                    input_tokens: result.input_tokens,
                    cached_tokens: result.cached_tokens,
                    output_tokens: result.output_tokens,
                    cost_usd_micros: result.cost_usd_micros,
                    error_text: None::<String>,
                })
                .await?;

                update!(thread {
                    status: ThreadStatus::Idle,
                    last_message_at: Some(laravel::now()),
                })
                .await?;

                ThreadCompleted {
                    thread_id: thread.id,
                    bot_id: bot.id,
                    message_id: saved.id,
                    input_tokens: saved.input_tokens,
                    cached_tokens: saved.cached_tokens,
                    output_tokens: saved.output_tokens,
                    cost_usd_micros: saved.cost_usd_micros,
                }
                .dispatch()
                .await?;

                Ok(())
            }
            Err(error) => {
                record_failure(
                    &mut thread,
                    &bot,
                    provider_kind.as_str(),
                    &model_name,
                    error.to_string(),
                )
                .await
            }
        }
    }
}

async fn flush_delta(thread_id: i64, bot_id: i64, pending: &mut String) {
    if pending.is_empty() {
        return;
    }

    let delta = std::mem::take(pending);
    if let Err(error) = (ThreadDelta {
        thread_id,
        bot_id,
        delta,
    })
    .dispatch()
    .await
    {
        tracing::warn!(%error, thread_id, "failed to broadcast thread delta");
    }
}

async fn record_failure(
    thread: &mut Thread,
    bot: &Bot,
    provider: &str,
    model: &str,
    error: String,
) -> laravel::Result<()> {
    create!(Message {
        thread_id: thread.id,
        role: MessageRole::Assistant,
        content_md: String::new(),
        provider: Some(provider.to_owned()),
        model: Some(model.to_owned()),
        input_tokens: 0,
        cached_tokens: 0,
        output_tokens: 0,
        cost_usd_micros: 0,
        error_text: Some(error.clone()),
    })
    .await?;

    update!(thread {
        status: ThreadStatus::Failed,
        last_message_at: Some(laravel::now()),
    })
    .await?;

    ThreadFailed {
        thread_id: thread.id,
        bot_id: bot.id,
        error,
    }
    .dispatch()
    .await?;

    Ok(())
}
