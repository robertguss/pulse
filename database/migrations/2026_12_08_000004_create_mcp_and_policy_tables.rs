use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("mcp_instances", |table| {
            table.id();
            table.string("name").length(64).unique();
            table.string("label");
            table.string("transport").length(32);
            table.string("command_or_url");
            table.text("args_json").default("[]");
            table.text("secrets_json");
            table.boolean("enabled").default(true);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("bot_mcp_grants", |table| {
            table.id();
            table.foreign_id("bot_id").constrained().cascade_on_delete();
            table
                .foreign_id("mcp_instance_id")
                .constrained()
                .cascade_on_delete();
            table.string("default_policy").length(16).default("ask");
            table.timestamps();

            table.unique(["bot_id", "mcp_instance_id"]);
        })
        .await?;

    tx.schema()
        .create("tool_policies", |table| {
            table.id();
            table.foreign_id("bot_id").constrained().cascade_on_delete();
            table.string("tool_name").length(160);
            table.string("policy").length(16);
            table.timestamps();

            table.unique(["bot_id", "tool_name"]);
        })
        .await?;

    tx.schema()
        .alter("bots", |table| {
            table
                .text("enabled_builtins_json")
                .default(r#"["memory_read","memory_write","workspace_list","workspace_read","workspace_write"]"#);
        })
        .await?;

    tx.schema()
        .alter("messages", |table| {
            table.long_text("tool_calls_json").nullable();
            table.string("tool_call_id").length(128).nullable();
        })
        .await?;

    tx.schema()
        .alter("approvals", |table| {
            table.big_integer("thread_id").nullable().index();
        })
        .await
}
