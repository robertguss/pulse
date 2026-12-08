use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("routines", |table| {
            table.id();
            table.foreign_id("bot_id").constrained().cascade_on_delete();
            table.string("name").length(120);
            table.string("schedule_text").length(160);
            table.string("schedule_cron").length(64);
            table.string("timezone").length(64).default("America/New_York");
            table.long_text("prompt");
            table.string("provider_override").length(32).nullable();
            table.string("model_override").length(128).nullable();
            table.boolean("enabled").default(true);
            table.timestamp("last_run_at").nullable();
            table.timestamp("next_run_at").nullable();
            table.timestamps();

            table.index(["enabled", "next_run_at"]);
            table.index("bot_id");
        })
        .await?;

    tx.schema()
        .alter("threads", |table| {
            table.big_integer("routine_id").nullable().index();
        })
        .await
}
