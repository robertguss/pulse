use app::agent::routines::dispatch_due_routines;
use app::agent::schedule::{compute_next_run, parse_schedule};
use app::events::RoutineTriggered;
use app::models::{Bot, Message, MessageRole, Routine, Thread, ThreadSource};
use app::workflows::AgentTurnWorkflow;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::{broadcast, workflow};

#[test]
fn schedule_parser_handles_plain_english_cron_and_timezones() {
    let cases = [
        ("every 15 minutes", "UTC", "*/15 * * * *"),
        ("hourly", "UTC", "0 * * * *"),
        ("every 2 hours", "UTC", "0 */2 * * *"),
        ("every weekday at 8:00 AM", "America/New_York", "0 8 * * 1-5"),
        ("every morning at 7:30am", "America/New_York", "30 7 * * *"),
        ("daily at 21:30", "UTC", "30 21 * * *"),
        ("every friday at 4:30 pm", "America/Los_Angeles", "30 16 * * 5"),
        ("monthly on the 15th at noon", "UTC", "0 12 15 * *"),
        ("5 9 * * 1-5", "Europe/London", "5 9 * * 1-5"),
    ];

    for (raw, tz, expected_cron) in cases {
        let parsed = parse_schedule(raw, tz).expect("valid schedule");
        assert_eq!(parsed.cron, expected_cron, "failed for {raw}");
        assert_eq!(parsed.timezone, tz);
    }

    assert!(parse_schedule("whenever I feel like it", "UTC").is_err());
    assert!(parse_schedule("daily at 8:00 AM", "Mars/Olympus_Mons").is_err());

    let anchor: Timestamp = "2026-12-08T12:00:00Z".parse().expect("timestamp");
    let ny_next = compute_next_run("0 8 * * 1-5", "America/New_York", anchor).expect("ny next");
    assert_eq!(ny_next.to_string(), "2026-12-08T13:00:00Z");

    let utc_next = compute_next_run("0 8 * * 1-5", "UTC", anchor).expect("utc next");
    assert_eq!(utc_next.to_string(), "2026-12-09T08:00:00Z");
}

#[laravel::test]
async fn routine_crud_validation_pause_resume_and_run_now(app: Application) -> laravel::Result<()> {
    let bot = create!(Bot::factory() {
        slug: "work",
        name: "Work",
        default_provider: "openrouter",
        default_model: "anthropic/claude-sonnet-4",
    })
    .await?;
    let workflows = workflow::fake();
    let broadcasts = broadcast::fake();

    app.post(format!("/bots/{}/routines", bot.id))
        .form([
            ("name", "Bad Schedule"),
            ("schedule_text", "sometime next week maybe"),
            ("timezone", "America/New_York"),
            ("prompt", "Check Slack"),
        ])
        .await
        .assert_invalid(&["schedule_text"]);

    app.post(format!("/bots/{}/routines", bot.id))
        .form([
            ("name", "Morning Work Triage"),
            ("schedule_text", "every weekday at 8:00 AM"),
            ("timezone", "America/New_York"),
            ("prompt", "Summarize unread Slack and Notion items."),
            ("provider_override", "openrouter"),
            ("model_override", "google/gemini-2.5-flash-lite"),
        ])
        .await
        .assert_redirect_to("/?bot=work&tab=routines");

    let routine = Routine::query().first().await?.expect("routine created");
    assert_eq!(routine.schedule_cron, "0 8 * * 1-5");
    assert_eq!(routine.timezone, "America/New_York");
    assert_eq!(routine.provider_override.as_deref(), Some("openrouter"));
    assert_eq!(routine.model_override.as_deref(), Some("google/gemini-2.5-flash-lite"));
    assert!(routine.enabled);
    assert!(routine.next_run_at.is_some());

    app.patch(format!("/routines/{}", routine.id))
        .json(json!({ "enabled": false }))
        .await
        .assert_redirect_to("/?bot=work&tab=routines");

    let paused = Routine::find_or_fail(routine.id).await?;
    assert!(!paused.enabled);
    assert!(paused.next_run_at.is_none());
    assert_eq!(paused.model_override.as_deref(), Some("google/gemini-2.5-flash-lite"));

    app.patch(format!("/routines/{}", routine.id))
        .json(json!({
            "enabled": true,
            "schedule_text": "every 30 minutes",
        }))
        .await
        .assert_redirect_to("/?bot=work&tab=routines");

    let resumed = Routine::find_or_fail(routine.id).await?;
    assert!(resumed.enabled);
    assert_eq!(resumed.schedule_cron, "*/30 * * * *");
    assert!(resumed.next_run_at.is_some());

    app.post(format!("/routines/{}/runs", routine.id))
        .await
        .assert_redirect();

    let run_thread = Thread::query().first().await?.expect("routine run thread");
    assert_eq!(run_thread.bot_id, bot.id);
    assert_eq!(run_thread.routine_id, Some(routine.id));
    assert_eq!(run_thread.source, ThreadSource::Routine);
    assert_eq!(run_thread.provider_override.as_deref(), Some("openrouter"));
    assert_eq!(
        run_thread.model_override.as_deref(),
        Some("google/gemini-2.5-flash-lite")
    );
    assert!(run_thread.title.starts_with("Morning Work Triage · "));

    let prompt_message = Message::query()
        .filter(Message::thread_id.eq(run_thread.id) & Message::role.eq(MessageRole::User))
        .first()
        .await?
        .expect("prompt message saved");
    assert_eq!(prompt_message.content_md, "Summarize unread Slack and Notion items.");

    let after_run = Routine::find_or_fail(routine.id).await?;
    assert!(after_run.last_run_at.is_some());

    workflows.assert_started_where::<AgentTurnWorkflow>(|run| run.thread_id == run_thread.id);
    broadcasts.assert_broadcasted_where::<RoutineTriggered>(|event| {
        event.channels == ["private-pulse.workspace"]
            && event.payload["routine_id"] == routine.id
            && event.payload["thread_id"] == run_thread.id
    });

    app.delete(format!("/routines/{}", routine.id))
        .await
        .assert_redirect_to("/?bot=work&tab=routines");
    app.assert_database_count("routines", 0).await;

    Ok(())
}

#[laravel::test]
async fn due_routine_dispatcher_fires_on_time_advances_next_run_and_skips_paused(
    app: Application,
) -> laravel::Result<()> {
    let start: Timestamp = "2026-12-08T13:00:00Z".parse().expect("timestamp");
    app.travel_to(start);

    let bot = create!(Bot::factory() { slug: "finance", name: "Finance" }).await?;
    let workflows = workflow::fake();
    let broadcasts = broadcast::fake();

    let due_at = compute_next_run("*/15 * * * *", "UTC", start).expect("next run");
    let active = create!(Routine::factory() {
        bot_id: bot.id,
        name: "Cashflow Check",
        schedule_text: "every 15 minutes",
        schedule_cron: "*/15 * * * *",
        timezone: "UTC",
        prompt: "Check Mercury balance and daily spend.",
        enabled: true,
        next_run_at: Some(due_at),
    })
    .await?;

    let _paused = create!(Routine::factory() {
        bot_id: bot.id,
        name: "Paused Audit",
        schedule_text: "every 15 minutes",
        schedule_cron: "*/15 * * * *",
        timezone: "UTC",
        prompt: "Should never fire while paused.",
        enabled: false,
        next_run_at: Some(start),
    })
    .await?;

    assert_eq!(dispatch_due_routines().await?, 0);

    app.travel_to(due_at);
    assert_eq!(dispatch_due_routines().await?, 1);

    let updated = Routine::find_or_fail(active.id).await?;
    assert_eq!(updated.last_run_at, Some(due_at));
    let next_run = updated.next_run_at.expect("advanced next_run_at");
    assert!(next_run > due_at);

    assert_eq!(dispatch_due_routines().await?, 0);

    let threads = Thread::query()
        .filter(Thread::routine_id.eq(Some(active.id)))
        .get()
        .await?;
    assert_eq!(threads.len(), 1);
    workflows.assert_started_where::<AgentTurnWorkflow>(|run| run.thread_id == threads[0].id);
    broadcasts.assert_broadcasted_where::<RoutineTriggered>(|event| event.payload["routine_id"] == active.id);

    Ok(())
}
