use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::{Bot, Thread, ThreadSource, ThreadStatus};

#[laravel::input]
#[validate(anyone)]
pub struct StoreThread {
    #[validate(max_length(160))]
    pub title: Option<String>,
    #[validate(max_length(32))]
    pub provider_override: Option<String>,
    #[validate(max_length(128))]
    pub model_override: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct UpdateThread {
    #[validate(max_length(160))]
    pub title: Option<String>,
    #[validate(max_length(32))]
    pub provider_override: Option<String>,
    #[validate(max_length(128))]
    pub model_override: Option<String>,
}

pub async fn store(bot: Bot, Valid(input): Valid<StoreThread>) -> laravel::Result<Redirect> {
    let title = input
        .title
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "New chat".to_owned());

    let thread = create!(Thread {
        bot_id: bot.id,
        routine_id: None::<i64>,
        title,
        source: ThreadSource::Chat,
        provider_override: input.provider_override,
        model_override: input.model_override,
        status: ThreadStatus::Idle,
        last_message_at: None::<laravel::time::Timestamp>,
        compacted_summary: None::<String>,
        compacted_through_message_id: None::<i64>,
    })
    .await?;

    Ok(Redirect::to(format!("/?bot={}&thread={}", bot.slug, thread.id)))
}

pub async fn update(mut thread: Thread, Valid(input): Valid<UpdateThread>) -> laravel::Result<Redirect> {
    let bot = Bot::find_or_fail(thread.bot_id).await?;
    let next_title = input
        .title
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| thread.title.clone());

    update!(thread {
        title: next_title,
        provider_override: input.provider_override,
        model_override: input.model_override,
    })
    .await?;

    Ok(Redirect::to(format!("/?bot={}&thread={}", bot.slug, thread.id)).with("status", "Thread settings updated."))
}

pub async fn destroy(thread: Thread) -> laravel::Result<Redirect> {
    let bot = Bot::find_or_fail(thread.bot_id).await?;
    thread.delete().await?;

    Ok(Redirect::to(format!("/?bot={}", bot.slug)).with("status", "Thread deleted."))
}
