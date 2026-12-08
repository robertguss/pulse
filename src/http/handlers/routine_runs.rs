use laravel::prelude::*;

use crate::agent::routines::trigger_routine;
use crate::models::{Bot, Routine};

pub async fn store(routine: Routine) -> laravel::Result<Redirect> {
    let bot = Bot::find_or_fail(routine.bot_id).await?;
    let thread = trigger_routine(routine).await?;

    Ok(Redirect::to(format!("/?bot={}&thread={}&tab=chat", bot.slug, thread.id)).with("status", "Routine triggered."))
}
