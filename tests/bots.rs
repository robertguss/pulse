use app::models::Bot;
use laravel::testing::prelude::*;

#[laravel::test]
async fn dashboard_renders_bots_and_approvals(app: Application) -> laravel::Result<()> {
    let bot = Bot::factory().create().await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .has("bots")
        .has("approvals");

    app.assert_database_has("bots", json!({ "id": bot.id, "slug": bot.slug }))
        .await;

    Ok(())
}

#[laravel::test]
async fn creating_a_bot_persists_it_and_redirects(app: Application) -> laravel::Result<()> {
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
        .assert_redirect_to("/");

    app.assert_database_has(
        "bots",
        json!({
            "slug": "work",
            "name": "Work",
            "default_provider": "openrouter",
        }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn creating_a_bot_rejects_duplicate_slug(app: Application) -> laravel::Result<()> {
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

    app.assert_database_count("bots", 1).await;

    Ok(())
}
