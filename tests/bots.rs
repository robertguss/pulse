use app::agent::memory::MemoryStore;
use app::models::Bot;
use laravel::testing::prelude::*;

#[laravel::test]
async fn dashboard_renders_bots_threads_memory_and_spend(app: Application) -> laravel::Result<()> {
    let temp = std::env::temp_dir().join(format!(
        "pulse-dash-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    app.swap(MemoryStore::new(&temp));
    let bot = Bot::factory().create().await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .has("bots")
        .has("activeBot")
        .has("threads")
        .has("messages")
        .has("userMd")
        .has("botMemory")
        .has("approvals")
        .has("providerKeys")
        .has("spend");

    app.assert_database_has("bots", json!({ "id": bot.id, "slug": bot.slug }))
        .await;

    let _ = std::fs::remove_dir_all(&temp);

    Ok(())
}

#[laravel::test]
async fn creating_a_bot_persists_it_and_redirects_to_bot(app: Application) -> laravel::Result<()> {
    app.post("/bots")
        .form([
            ("slug", "work"),
            ("name", "Work"),
            ("description", "Slack and Notion manager"),
            ("avatar_emoji", "💼"),
            ("default_provider", "openrouter"),
            ("default_model", "anthropic/claude-sonnet-4"),
        ])
        .await
        .assert_redirect_to("/?bot=work");

    app.assert_database_has(
        "bots",
        json!({
            "slug": "work",
            "name": "Work",
            "default_provider": "openrouter",
        }),
    )
    .await;

    let bot = Bot::query().first().await?.expect("bot exists");
    app.patch(format!("/bots/{}", bot.id))
        .form([
            ("default_provider", "openrouter"),
            ("default_model", "anthropic/claude-sonnet-5.5"),
        ])
        .await
        .assert_redirect_to("/?bot=work");

    let updated = Bot::find_or_fail(bot.id).await?;
    assert_eq!(updated.default_model, "anthropic/claude-sonnet-5.5");

    Ok(())
}

#[laravel::test]
async fn creating_a_bot_rejects_duplicate_or_unsafe_slug(app: Application) -> laravel::Result<()> {
    let existing = Bot::factory().create().await?;

    app.post("/bots")
        .form([
            ("slug", existing.slug.as_str()),
            ("name", "Duplicate"),
            ("avatar_emoji", "🤖"),
            ("default_provider", "openrouter"),
            ("default_model", "anthropic/claude-sonnet-4"),
        ])
        .await
        .assert_redirect()
        .assert_invalid(&["slug"]);

    app.post("/bots")
        .form([
            ("slug", "../escape"),
            ("name", "Unsafe"),
            ("avatar_emoji", "🤖"),
            ("default_provider", "openrouter"),
            ("default_model", "anthropic/claude-sonnet-4"),
        ])
        .await
        .assert_redirect()
        .assert_invalid(&["slug"]);

    app.assert_database_count("bots", 1).await;

    Ok(())
}
