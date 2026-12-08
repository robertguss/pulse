use laravel::container::Inject;
use laravel::prelude::*;

use crate::agent::context::compact_thread;
use crate::agent::llm::LlmRouter;
use crate::models::{Bot, Thread};

pub async fn store(mut thread: Thread, llm: Inject<LlmRouter>) -> laravel::Result<Redirect> {
    let bot = Bot::find_or_fail(thread.bot_id).await?;
    let thread_id = thread.id;

    match compact_thread(&mut thread, &bot, &llm).await? {
        Ok(cutoff_id) => Ok(Redirect::to(format!("/?bot={}&thread={thread_id}&tab=chat", bot.slug))
            .with("status", format!("Thread compacted through message #{cutoff_id}."))),
        Err(reason) => {
            Ok(Redirect::to(format!("/?bot={}&thread={thread_id}&tab=chat", bot.slug)).with("status", reason))
        }
    }
}
