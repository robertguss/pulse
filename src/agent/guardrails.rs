use laravel::db;
use laravel::model::create;
use laravel::prelude::*;
use serde::Serialize;

use crate::models::WorkspaceSetting;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GuardrailStatus {
    pub hourly_spend_cap_micros: Option<i64>,
    pub daily_spend_cap_micros: Option<i64>,
    pub hourly_spent_micros: i64,
    pub daily_spent_micros: i64,
    pub routines_paused: bool,
}

pub async fn load_settings() -> laravel::Result<WorkspaceSetting> {
    if let Some(existing) = WorkspaceSetting::query()
        .order_by(WorkspaceSetting::id.asc())
        .first()
        .await?
    {
        return Ok(existing);
    }

    create!(WorkspaceSetting {
        hourly_spend_cap_micros: None::<i64>,
        daily_spend_cap_micros: None::<i64>,
        routines_paused: false,
    })
    .await
}

pub async fn guardrail_status() -> laravel::Result<GuardrailStatus> {
    let settings = load_settings().await?;
    let now = laravel::now();
    let hour_cutoff = (now.clone() - 1.hour()).timestamp();
    let day_cutoff = (now - 24.hours()).timestamp();

    let hourly_spent_micros = spent_since(hour_cutoff).await?;
    let daily_spent_micros = spent_since(day_cutoff).await?;

    Ok(GuardrailStatus {
        hourly_spend_cap_micros: settings.hourly_spend_cap_micros,
        daily_spend_cap_micros: settings.daily_spend_cap_micros,
        hourly_spent_micros,
        daily_spent_micros,
        routines_paused: settings.routines_paused,
    })
}

pub async fn check_spend_caps() -> laravel::Result<Result<(), String>> {
    let status = guardrail_status().await?;

    if let Some(cap) = status.hourly_spend_cap_micros
        && status.hourly_spent_micros >= cap
    {
        return Ok(Err(format!(
            "Hourly spend cap ({}) reached ({} spent in the last hour). Adjust cap in Providers & Spend to continue.",
            format_usd(cap),
            format_usd(status.hourly_spent_micros),
        )));
    }

    if let Some(cap) = status.daily_spend_cap_micros
        && status.daily_spent_micros >= cap
    {
        return Ok(Err(format!(
            "Daily spend cap ({}) reached ({} spent in the last 24 hours). Adjust cap in Providers & Spend to continue.",
            format_usd(cap),
            format_usd(status.daily_spent_micros),
        )));
    }

    Ok(Ok(()))
}

async fn spent_since(cutoff: laravel::time::Timestamp) -> laravel::Result<i64> {
    let total: i64 = db::query!(
        "SELECT COALESCE(SUM(cost_usd_micros), 0) \
         FROM messages \
         WHERE role = 'assistant' AND created_at >= {cutoff}"
    )
    .scalar()
    .await?
    .unwrap_or(0);

    Ok(total)
}

pub fn parse_usd_to_micros(raw: Option<&str>) -> Result<Option<i64>, String> {
    let Some(text) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let cleaned = text.trim_start_matches('$').trim();
    let dollars: f64 = cleaned
        .parse()
        .map_err(|_| "Enter a valid dollar amount such as 5.00.".to_owned())?;
    if !dollars.is_finite() || dollars < 0.0 || dollars > 10_000.0 {
        return Err("Spend cap must be between $0.00 and $10,000.00.".to_owned());
    }
    if dollars == 0.0 {
        return Ok(None);
    }
    Ok(Some((dollars * 1_000_000.0).round() as i64))
}

fn format_usd(micros: i64) -> String {
    let dollars = micros as f64 / 1_000_000.0;
    if dollars < 0.01 && dollars > 0.0 {
        format!("${dollars:.4}")
    } else {
        format!("${dollars:.2}")
    }
}
