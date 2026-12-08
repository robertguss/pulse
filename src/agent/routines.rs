use laravel::model::{create, update};
use laravel::time::Dates;

use crate::agent::guardrails::load_settings;
use crate::agent::schedule::compute_next_run;
use crate::events::RoutineTriggered;
use crate::models::{Message, MessageRole, Routine, Thread, ThreadSource, ThreadStatus};
use crate::workflows::AgentTurnWorkflow;

pub async fn trigger_routine(mut routine: Routine) -> laravel::Result<Thread> {
    let now_zoned = laravel::now();
    let now_ts = now_zoned.timestamp();

    let date_label = now_zoned
        .in_tz(&routine.timezone)
        .map(|local| local.format("%b %-d, %-I:%M %p"))
        .unwrap_or_else(|_| now_zoned.format("%b %-d, %H:%M UTC"));

    let thread = create!(Thread {
        bot_id: routine.bot_id,
        routine_id: Some(routine.id),
        title: format!("{} · {}", routine.name, date_label),
        source: ThreadSource::Routine,
        provider_override: routine.provider_override.clone(),
        model_override: routine.model_override.clone(),
        status: ThreadStatus::Running,
        last_message_at: Some(now_ts),
        compacted_summary: None::<String>,
        compacted_through_message_id: None::<i64>,
    })
    .await?;

    create!(Message {
        thread_id: thread.id,
        role: MessageRole::User,
        content_md: routine.prompt.clone(),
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

    let next_run_at = if routine.enabled {
        compute_next_run(&routine.schedule_cron, &routine.timezone, now_ts).ok()
    } else {
        None
    };

    update!(routine {
        last_run_at: Some(now_ts),
        next_run_at,
    })
    .await?;

    AgentTurnWorkflow { thread_id: thread.id }
        .start()
        .on_queue("routines")
        .unique(format!("pulse.thread.{}", thread.id))
        .await?;

    RoutineTriggered {
        routine_id: routine.id,
        bot_id: routine.bot_id,
        thread_id: thread.id,
    }
    .dispatch()
    .await?;

    Ok(thread)
}

pub async fn dispatch_due_routines() -> laravel::Result<usize> {
    if load_settings().await?.routines_paused {
        return Ok(0);
    }

    let now_ts = laravel::now().timestamp();

    let due = Routine::query()
        .filter(Routine::enabled.eq(true) & Routine::next_run_at.is_not_null() & Routine::next_run_at.le(now_ts))
        .order_by(Routine::next_run_at.asc())
        .get()
        .await?;

    let mut dispatched = 0;
    for routine in due {
        trigger_routine(routine).await?;
        dispatched += 1;
    }

    Ok(dispatched)
}
