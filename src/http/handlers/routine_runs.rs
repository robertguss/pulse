use laravel::prelude::*;

use crate::agent::guardrails::load_settings;
use crate::agent::routines::trigger_routine;
use crate::models::{Bot, Routine};

pub async fn store(routine: Routine) -> laravel::Result<Redirect> {
    let bot = Bot::find_or_fail(routine.bot_id).await?;
    if load_settings().await?.routines_paused {
        return Ok(Redirect::to(format!("/?bot={}&tab=routines", bot.slug)).with(
            "status",
            "Routines are paused by the emergency kill switch. Resume routines first.",
        ));
    }

    let thread = trigger_routine(routine).await?;

    Ok(Redirect::to(format!("/?bot={}&thread={}&tab=chat", bot.slug, thread.id)).with("status", "Routine triggered."))
}
