use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("push_subscriptions", |table| {
            table.id();
            table.string("device_label").length(120);
            table.string("endpoint").length(512).unique();
            table.string("p256dh").length(128);
            table.text("auth");
            table.timestamps();
        })
        .await
}
