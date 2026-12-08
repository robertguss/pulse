use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::agent::guardrails::{load_settings, parse_usd_to_micros};

#[laravel::input]
#[validate(anyone)]
pub struct UpdateGuardrails {
    #[validate(max_length(32))]
    pub hourly_spend_cap_usd: Option<String>,
    #[validate(max_length(32))]
    pub daily_spend_cap_usd: Option<String>,
    pub routines_paused: Option<bool>,
}

pub async fn update(Valid(input): Valid<UpdateGuardrails>) -> laravel::Result<Redirect> {
    let hourly = match parse_usd_to_micros(input.hourly_spend_cap_usd.as_deref()) {
        Ok(value) => value,
        Err(err) => invalid!(hourly_spend_cap_usd => err),
    };

    let daily = match parse_usd_to_micros(input.daily_spend_cap_usd.as_deref()) {
        Ok(value) => value,
        Err(err) => invalid!(daily_spend_cap_usd => err),
    };

    let mut settings = load_settings().await?;
    let next_paused = input.routines_paused.unwrap_or(settings.routines_paused);

    update!(settings {
        hourly_spend_cap_micros: hourly,
        daily_spend_cap_micros: daily,
        routines_paused: next_paused,
    })
    .await?;

    Ok(Redirect::to("/?tab=settings").with("status", "Spend guardrails updated."))
}

pub async fn toggle_kill_switch() -> laravel::Result<Redirect> {
    let mut settings = load_settings().await?;
    let next_paused = !settings.routines_paused;

    update!(settings {
        routines_paused: next_paused,
    })
    .await?;

    let status = if next_paused {
        "Emergency kill switch enabled: all scheduled routines are paused."
    } else {
        "Kill switch cleared: scheduled routines resumed."
    };

    Ok(Redirect::back().with("status", status))
}
