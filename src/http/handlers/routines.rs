use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::agent::schedule::{compute_next_run, parse_schedule};
use crate::models::{Bot, Routine};

#[laravel::input]
#[validate(anyone)]
pub struct StoreRoutine {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(required, max_length(120))]
    pub schedule_text: String,
    #[validate(max_length(64))]
    pub timezone: Option<String>,
    #[validate(required, max_length(8000))]
    pub prompt: String,
    #[validate(max_length(32))]
    pub provider_override: Option<String>,
    #[validate(max_length(128))]
    pub model_override: Option<String>,
    pub enabled: Option<bool>,
}

#[laravel::input]
#[validate(anyone)]
pub struct UpdateRoutine {
    #[validate(max_length(120))]
    pub name: Option<String>,
    #[validate(max_length(120))]
    pub schedule_text: Option<String>,
    #[validate(max_length(64))]
    pub timezone: Option<String>,
    #[validate(max_length(8000))]
    pub prompt: Option<String>,
    #[validate(max_length(32))]
    pub provider_override: Option<String>,
    #[validate(max_length(128))]
    pub model_override: Option<String>,
    pub enabled: Option<bool>,
}

pub async fn store(bot: Bot, Valid(input): Valid<StoreRoutine>) -> laravel::Result<Redirect> {
    let raw_timezone = input.timezone.as_deref().unwrap_or("UTC");
    let parsed = match parse_schedule(&input.schedule_text, raw_timezone) {
        Ok(parsed) => parsed,
        Err(err) => invalid!(schedule_text => err.to_string()),
    };

    let enabled = input.enabled.unwrap_or(true);
    let next_run_at = if enabled {
        match compute_next_run(&parsed.cron, &parsed.timezone, laravel::now().timestamp()) {
            Ok(ts) => Some(ts),
            Err(err) => invalid!(schedule_text => err.to_string()),
        }
    } else {
        None
    };

    let routine = create!(Routine {
        bot_id: bot.id,
        name: input.name.trim().to_owned(),
        schedule_text: input.schedule_text.trim().to_owned(),
        schedule_cron: parsed.cron,
        timezone: parsed.timezone,
        prompt: input.prompt.trim().to_owned(),
        provider_override: clean_optional(input.provider_override),
        model_override: clean_optional(input.model_override),
        enabled,
        last_run_at: None::<laravel::time::Timestamp>,
        next_run_at,
    })
    .await?;

    Ok(Redirect::to(format!("/?bot={}&tab=routines", bot.slug))
        .with("status", format!("Created routine '{}'.", routine.name)))
}

pub async fn update(mut routine: Routine, Valid(input): Valid<UpdateRoutine>) -> laravel::Result<Redirect> {
    let bot = Bot::find_or_fail(routine.bot_id).await?;

    let next_name = input
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| routine.name.clone());

    let next_prompt = input
        .prompt
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| routine.prompt.clone());

    let schedule_changed = input.schedule_text.is_some() || input.timezone.is_some();
    let candidate_schedule = input
        .schedule_text
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(&routine.schedule_text);
    let candidate_timezone = input
        .timezone
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(&routine.timezone);

    let (next_schedule_text, next_cron, next_timezone) = if schedule_changed {
        let parsed = match parse_schedule(candidate_schedule, candidate_timezone) {
            Ok(parsed) => parsed,
            Err(err) => invalid!(schedule_text => err.to_string()),
        };
        (candidate_schedule.to_owned(), parsed.cron, parsed.timezone)
    } else {
        (
            routine.schedule_text.clone(),
            routine.schedule_cron.clone(),
            routine.timezone.clone(),
        )
    };

    let next_enabled = input.enabled.unwrap_or(routine.enabled);
    let next_run_at = if !next_enabled {
        None
    } else if schedule_changed || !routine.enabled || routine.next_run_at.is_none() {
        match compute_next_run(&next_cron, &next_timezone, laravel::now().timestamp()) {
            Ok(ts) => Some(ts),
            Err(err) => invalid!(schedule_text => err.to_string()),
        }
    } else {
        routine.next_run_at
    };

    let next_provider_override = match input.provider_override {
        Some(value) => clean_optional(Some(value)),
        None => routine.provider_override.clone(),
    };

    let next_model_override = match input.model_override {
        Some(value) => clean_optional(Some(value)),
        None => routine.model_override.clone(),
    };

    update!(routine {
        name: next_name,
        schedule_text: next_schedule_text,
        schedule_cron: next_cron,
        timezone: next_timezone,
        prompt: next_prompt,
        provider_override: next_provider_override,
        model_override: next_model_override,
        enabled: next_enabled,
        next_run_at,
    })
    .await?;

    let message = if next_enabled {
        "Routine updated."
    } else {
        "Routine paused."
    };

    Ok(Redirect::to(format!("/?bot={}&tab=routines", bot.slug)).with("status", message))
}

pub async fn destroy(routine: Routine) -> laravel::Result<Redirect> {
    let bot = Bot::find_or_fail(routine.bot_id).await?;
    routine.delete().await?;

    Ok(Redirect::to(format!("/?bot={}&tab=routines", bot.slug)).with("status", "Routine deleted."))
}

fn clean_optional(value: Option<String>) -> Option<String> {
    value
        .map(|raw| raw.trim().to_owned())
        .filter(|trimmed| !trimmed.is_empty())
}
