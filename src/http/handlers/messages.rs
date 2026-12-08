use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::{Bot, Message, MessageRole, Thread, ThreadStatus};
use crate::workflows::AgentTurnWorkflow;

#[laravel::input]
#[validate(anyone)]
pub struct StoreMessage {
    #[validate(required, max_length(32000))]
    pub content_md: String,
}

pub async fn store(mut thread: Thread, Valid(input): Valid<StoreMessage>) -> laravel::Result<Redirect> {
    let bot = Bot::find_or_fail(thread.bot_id).await?;

    create!(Message {
        thread_id: thread.id,
        role: MessageRole::User,
        content_md: input.content_md.clone(),
        provider: None::<String>,
        model: None::<String>,
        input_tokens: 0,
        cached_tokens: 0,
        output_tokens: 0,
        cost_usd_micros: 0,
        error_text: None::<String>,
        tool_calls_json: None::<String>,
        tool_call_id: None::<String>,
    })
    .await?;

    let next_title = if thread.title == "New chat" {
        derive_thread_title(&input.content_md)
    } else {
        thread.title.clone()
    };

    let next_status = if thread.status == ThreadStatus::AwaitingApproval {
        ThreadStatus::AwaitingApproval
    } else {
        ThreadStatus::Running
    };

    update!(thread {
        title: next_title,
        status: next_status,
        last_message_at: Some(laravel::now()),
    })
    .await?;

    AgentTurnWorkflow { thread_id: thread.id }
        .start()
        .on_queue("chat")
        .unique(format!("pulse.thread.{}", thread.id))
        .await?;

    Ok(Redirect::to(format!("/?bot={}&thread={}", bot.slug, thread.id)))
}

fn derive_thread_title(prompt: &str) -> String {
    let first_line = prompt.lines().next().unwrap_or(prompt).trim();
    let mut chars = first_line.chars();
    let title: String = chars.by_ref().take(56).collect();
    if chars.next().is_some() {
        format!("{title}...")
    } else if title.is_empty() {
        "New chat".to_owned()
    } else {
        title
    }
}
