use laravel::container::Inject;
use laravel::event::{Event, listener};

use crate::agent::push::{PushNotifier, PushPayload};
use crate::events::{ApprovalRequested, ThreadCompleted};
use crate::models::{Bot, Message, Thread, ThreadSource};

#[listener(queued, tries = 2)]
pub async fn notify_approval_requested(
    event: Event<ApprovalRequested>,
    notifier: Inject<PushNotifier>,
) -> laravel::Result<()> {
    let Some(bot) = Bot::find(event.bot_id).await? else {
        return Ok(());
    };

    let url = match event.thread_id {
        Some(thread_id) => format!("/?bot={}&thread={thread_id}&tab=chat", bot.slug),
        None => format!("/?bot={}&tab=approvals", bot.slug),
    };

    let payload = PushPayload {
        title: format!("{} {} needs approval", bot.avatar_emoji, bot.name),
        body: format!("Approve tool '{}' to continue.", event.tool_name),
        url,
        tag: format!("pulse-approval-{}", event.approval_id),
    };

    notifier.send_to_all(&payload).await?;
    Ok(())
}

#[listener(queued, tries = 2)]
pub async fn notify_routine_completed(
    event: Event<ThreadCompleted>,
    notifier: Inject<PushNotifier>,
) -> laravel::Result<()> {
    let Some(thread) = Thread::find(event.thread_id).await? else {
        return Ok(());
    };

    if thread.source != ThreadSource::Routine {
        return Ok(());
    }

    let Some(bot) = Bot::find(event.bot_id).await? else {
        return Ok(());
    };

    let preview = Message::find(event.message_id)
        .await?
        .map(|msg| truncate_preview(&msg.content_md, 140))
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "Routine finished.".to_owned());

    let payload = PushPayload {
        title: format!("{} {}", bot.avatar_emoji, thread.title),
        body: preview,
        url: format!("/?bot={}&thread={}&tab=chat", bot.slug, thread.id),
        tag: format!("pulse-routine-{}", thread.id),
    };

    notifier.send_to_all(&payload).await?;
    Ok(())
}

fn truncate_preview(raw: &str, max_chars: usize) -> String {
    let compact = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = compact.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}...")
    } else {
        prefix
    }
}
