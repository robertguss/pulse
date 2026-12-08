use app::models::{Approval, ApprovalStatus, Bot, Message, MessageRole, ProviderKey, Routine, Thread};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn api_health_reports_database_counts(app: Application) -> laravel::Result<()> {
    let bot = Bot::factory().create().await?;
    let _thread = create!(Thread::factory() { bot_id: bot.id }).await?;
    let _key = ProviderKey::factory().create().await?;
    create!(Routine::factory() {
        bot_id: bot.id,
        enabled: true,
    })
    .await?;
    create!(Routine::factory() {
        bot_id: bot.id,
        enabled: false,
    })
    .await?;

    create!(Approval::factory() {
        bot_id: bot.id,
        status: ApprovalStatus::Pending,
    })
    .await?;

    create!(Approval::factory() {
        bot_id: bot.id,
        status: ApprovalStatus::Approved,
    })
    .await?;

    app.get("/api/v1/health").await.assert_ok().assert_json(json!({
        "app": "pulse",
        "laravel": laravel::VERSION,
        "bots": 1,
        "pending_approvals": 1,
        "threads": 1,
        "providers": 1,
        "mcp_instances": 0,
        "routines": 1,
        "push_subscriptions": 0,
    }));

    Ok(())
}

#[laravel::test]
async fn api_search_queries_messages_with_fts5_and_bot_filter(app: Application) -> laravel::Result<()> {
    let work = create!(Bot::factory() { slug: "work", name: "Work" }).await?;
    let finance = create!(Bot::factory() { slug: "finance", name: "Finance" }).await?;

    let work_thread = create!(Thread::factory() {
        bot_id: work.id,
        title: "Q4 Roadmap",
    })
    .await?;
    let finance_thread = create!(Thread::factory() {
        bot_id: finance.id,
        title: "Mercury Cashflow",
    })
    .await?;

    create!(Message::factory() {
        thread_id: work_thread.id,
        role: MessageRole::User,
        content_md: "Review quarterly roadmap milestones in Notion",
    })
    .await?;

    create!(Message::factory() {
        thread_id: finance_thread.id,
        role: MessageRole::Assistant,
        content_md: "Mercury checking balance covers quarterly tax reserve",
    })
    .await?;

    let all_response = app.get("/api/v1/search?q=quarterly").await;
    all_response.assert_ok();
    let all_json = all_response.json();
    assert_eq!(all_json["hits"].as_array().map(Vec::len), Some(2));

    let scoped_response = app
        .get(format!("/api/v1/search?q=quarterly&bot_id={}", finance.id))
        .await;
    scoped_response.assert_ok();
    let scoped_json = scoped_response.json();
    let scoped_hits = scoped_json["hits"].as_array().expect("hits array");
    assert_eq!(scoped_hits.len(), 1);
    assert_eq!(scoped_hits[0]["bot_slug"], "finance");

    let safe_punctuation = app.get("/api/v1/search?q=C%2B%2B%20---%20!!!").await;
    safe_punctuation.assert_ok();

    Ok(())
}
