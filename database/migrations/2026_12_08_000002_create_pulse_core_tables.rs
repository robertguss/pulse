use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("bots", |table| {
            table.id();
            table.string("slug").unique();
            table.string("name");
            table.text("description").nullable();
            table.string("avatar_emoji").default("🤖");
            table.string("default_provider").default("openrouter");
            table.string("default_model").default("anthropic/claude-sonnet-4");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("approvals", |table| {
            table.id();
            table.foreign_id("bot_id").constrained().cascade_on_delete();
            table.string("workflow_run_id").length(36);
            table.string("resume_token").unique();
            table.string("tool_name");
            table.long_text("tool_args_json");
            table.string("status").length(16).default("pending");
            table.timestamp("decided_at").nullable();
            table.timestamps();

            table.index(["status", "created_at"]);
            table.index("bot_id");
        })
        .await
}
