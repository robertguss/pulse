use laravel::db;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BotSpend {
    pub bot_id: i64,
    pub bot_slug: String,
    pub bot_name: String,
    pub message_count: i64,
    pub input_tokens: i64,
    pub cached_tokens: i64,
    pub output_tokens: i64,
    pub cost_usd_micros: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SpendSummary {
    pub total_input_tokens: i64,
    pub total_cached_tokens: i64,
    pub total_output_tokens: i64,
    pub total_cost_usd_micros: i64,
    pub per_bot: Vec<BotSpend>,
}

pub async fn summarize_spend() -> laravel::Result<SpendSummary> {
    let rows = db::query!(
        "SELECT b.id AS bot_id, b.slug AS bot_slug, b.name AS bot_name, \
         COUNT(m.id) AS message_count, \
         COALESCE(SUM(m.input_tokens), 0) AS input_tokens, \
         COALESCE(SUM(m.cached_tokens), 0) AS cached_tokens, \
         COALESCE(SUM(m.output_tokens), 0) AS output_tokens, \
         COALESCE(SUM(m.cost_usd_micros), 0) AS cost_usd_micros \
         FROM bots b \
         LEFT JOIN threads t ON t.bot_id = b.id \
         LEFT JOIN messages m ON m.thread_id = t.id AND m.role = 'assistant' \
         GROUP BY b.id, b.slug, b.name \
         ORDER BY cost_usd_micros DESC, b.id ASC"
    )
    .select()
    .await?;

    let mut per_bot = Vec::with_capacity(rows.len());
    let mut total_input_tokens = 0;
    let mut total_cached_tokens = 0;
    let mut total_output_tokens = 0;
    let mut total_cost_usd_micros = 0;

    for row in rows {
        let input_tokens: i64 = row.try_get("input_tokens")?;
        let cached_tokens: i64 = row.try_get("cached_tokens")?;
        let output_tokens: i64 = row.try_get("output_tokens")?;
        let cost_usd_micros: i64 = row.try_get("cost_usd_micros")?;

        total_input_tokens += input_tokens;
        total_cached_tokens += cached_tokens;
        total_output_tokens += output_tokens;
        total_cost_usd_micros += cost_usd_micros;

        per_bot.push(BotSpend {
            bot_id: row.try_get("bot_id")?,
            bot_slug: row.try_get("bot_slug")?,
            bot_name: row.try_get("bot_name")?,
            message_count: row.try_get("message_count")?,
            input_tokens,
            cached_tokens,
            output_tokens,
            cost_usd_micros,
        });
    }

    Ok(SpendSummary {
        total_input_tokens,
        total_cached_tokens,
        total_output_tokens,
        total_cost_usd_micros,
        per_bot,
    })
}
