use laravel::db::{AnyTransaction, Driver};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("provider_keys", |table| {
            table.id();
            table.string("provider").length(32);
            table.string("label");
            table.string("base_url").nullable();
            table.text("api_key");
            table.boolean("enabled").default(true);
            table.timestamps();

            table.index(["provider", "enabled"]);
        })
        .await?;

    tx.schema()
        .create("threads", |table| {
            table.id();
            table.foreign_id("bot_id").constrained().cascade_on_delete();
            table.string("title");
            table.string("source").length(16).default("chat");
            table.string("provider_override").length(32).nullable();
            table.string("model_override").length(128).nullable();
            table.string("status").length(24).default("idle");
            table.timestamp("last_message_at").nullable();
            table.timestamps();

            table.index(["bot_id", "last_message_at"]);
            table.index("status");
        })
        .await?;

    tx.schema()
        .create("messages", |table| {
            table.id();
            table.foreign_id("thread_id").constrained().cascade_on_delete();
            table.string("role").length(16);
            table.long_text("content_md");
            table.string("provider").length(32).nullable();
            table.string("model").length(128).nullable();
            table.big_integer("input_tokens").default(0);
            table.big_integer("cached_tokens").default(0);
            table.big_integer("output_tokens").default(0);
            table.big_integer("cost_usd_micros").default(0);
            table.text("error_text").nullable();
            table.timestamps();

            table.index(["thread_id", "id"]);
        })
        .await?;

    if tx.driver() == Driver::Sqlite {
        tx.query(
            "CREATE VIRTUAL TABLE messages_fts USING fts5(content_md, content='messages', content_rowid='id')",
        )
        .statement()
        .await?;

        tx.query(
            "CREATE TRIGGER messages_ai AFTER INSERT ON messages BEGIN INSERT INTO messages_fts(rowid, content_md) VALUES (new.id, new.content_md); END",
        )
        .statement()
        .await?;

        tx.query(
            "CREATE TRIGGER messages_ad AFTER DELETE ON messages BEGIN INSERT INTO messages_fts(messages_fts, rowid, content_md) VALUES ('delete', old.id, old.content_md); END",
        )
        .statement()
        .await?;

        tx.query(
            "CREATE TRIGGER messages_au AFTER UPDATE ON messages BEGIN INSERT INTO messages_fts(messages_fts, rowid, content_md) VALUES ('delete', old.id, old.content_md); INSERT INTO messages_fts(rowid, content_md) VALUES (new.id, new.content_md); END",
        )
        .statement()
        .await?;
    }

    Ok(())
}
