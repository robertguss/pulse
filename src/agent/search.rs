use laravel::db;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SearchHit {
    pub message_id: i64,
    pub thread_id: i64,
    pub thread_title: String,
    pub bot_id: i64,
    pub bot_slug: String,
    pub bot_name: String,
    pub role: String,
    pub snippet: String,
}

pub fn sanitize_fts_query(raw: &str) -> Option<String> {
    let terms: Vec<String> = raw
        .split_whitespace()
        .filter_map(|token| {
            let cleaned: String = token
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                .collect();

            if cleaned.is_empty() {
                None
            } else {
                Some(format!("\"{cleaned}\"*"))
            }
        })
        .collect();

    if terms.is_empty() { None } else { Some(terms.join(" ")) }
}

pub async fn search_messages(raw_query: &str, bot_id: Option<i64>, limit: i64) -> laravel::Result<Vec<SearchHit>> {
    let Some(fts_query) = sanitize_fts_query(raw_query) else {
        return Ok(Vec::new());
    };

    let clamped_limit = limit.clamp(1, 50);

    let rows = match bot_id {
        Some(bot_id) => {
            db::query!(
                "SELECT m.id AS message_id, t.id AS thread_id, t.title AS thread_title, \
                 b.id AS bot_id, b.slug AS bot_slug, b.name AS bot_name, m.role AS role, \
                 snippet(messages_fts, 0, '[', ']', '...', 18) AS snippet \
                 FROM messages_fts \
                 JOIN messages m ON m.id = messages_fts.rowid \
                 JOIN threads t ON t.id = m.thread_id \
                 JOIN bots b ON b.id = t.bot_id \
                 WHERE messages_fts MATCH {fts_query} AND b.id = {bot_id} \
                 ORDER BY bm25(messages_fts), m.id DESC \
                 LIMIT {clamped_limit}"
            )
            .select()
            .await?
        }
        None => {
            db::query!(
                "SELECT m.id AS message_id, t.id AS thread_id, t.title AS thread_title, \
                 b.id AS bot_id, b.slug AS bot_slug, b.name AS bot_name, m.role AS role, \
                 snippet(messages_fts, 0, '[', ']', '...', 18) AS snippet \
                 FROM messages_fts \
                 JOIN messages m ON m.id = messages_fts.rowid \
                 JOIN threads t ON t.id = m.thread_id \
                 JOIN bots b ON b.id = t.bot_id \
                 WHERE messages_fts MATCH {fts_query} \
                 ORDER BY bm25(messages_fts), m.id DESC \
                 LIMIT {clamped_limit}"
            )
            .select()
            .await?
        }
    };

    let mut hits = Vec::with_capacity(rows.len());
    for row in rows {
        hits.push(SearchHit {
            message_id: row.try_get("message_id")?,
            thread_id: row.try_get("thread_id")?,
            thread_title: row.try_get("thread_title")?,
            bot_id: row.try_get("bot_id")?,
            bot_slug: row.try_get("bot_slug")?,
            bot_name: row.try_get("bot_name")?,
            role: row.try_get("role")?,
            snippet: row.try_get("snippet")?,
        });
    }

    Ok(hits)
}
