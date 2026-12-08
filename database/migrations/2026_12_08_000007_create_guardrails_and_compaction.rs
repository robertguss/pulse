use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("workspace_settings", |table| {
            table.id();
            table.big_integer("hourly_spend_cap_micros").nullable();
            table.big_integer("daily_spend_cap_micros").nullable();
            table.boolean("routines_paused").default(false);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .alter("threads", |table| {
            table.long_text("compacted_summary").nullable();
            table.big_integer("compacted_through_message_id").nullable();
        })
        .await
}
