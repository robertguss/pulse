use laravel::db::seeder;
use laravel::model::create;

use crate::models::{Bot, User};

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    create!(User::factory() {
        name: "Owner",
        email: "owner@pulse.local",
    })
    .await?;

    let defaults = [
        (
            "work",
            "Work",
            "Manages Slack, Notion, Google Workspace, and GitHub for work.",
            "💼",
            "openrouter",
            "anthropic/claude-sonnet-5.5",
            r#"["memory_read","memory_write","workspace_list","workspace_read","workspace_write"]"#,
        ),
        (
            "finance",
            "Finance",
            "Read-only visibility into Mercury and budgeting for cashflow and debt tracking.",
            "💰",
            "openrouter",
            "anthropic/claude-sonnet-5.5",
            r#"["memory_read","memory_write"]"#,
        ),
        (
            "personal-ops",
            "Personal Ops",
            "Triages personal Google email, calendar, and everyday logistics.",
            "📬",
            "openrouter",
            "google/gemini-3.8-flash",
            r#"["memory_read","memory_write","workspace_list","workspace_read","workspace_write"]"#,
        ),
        (
            "research",
            "Research",
            "Runs scheduled digests and deep web research with cited sources.",
            "🔎",
            "openrouter",
            "google/gemini-3.8-flash",
            r#"["memory_read","memory_write","workspace_list","workspace_read","workspace_write"]"#,
        ),
        (
            "workspace",
            "Workspace",
            "Helps with personal projects, repos, notes, and engineering tasks.",
            "🛠️",
            "openrouter",
            "anthropic/claude-sonnet-5.5",
            r#"["memory_read","memory_write","workspace_list","workspace_read","workspace_write"]"#,
        ),
    ];

    for (slug, name, description, avatar_emoji, default_provider, default_model, enabled_builtins_json) in defaults {
        create!(Bot {
            slug,
            name,
            description: Some(description.to_owned()),
            avatar_emoji,
            default_provider,
            default_model,
            enabled_builtins_json,
        })
        .await?;
    }

    Ok(())
}
