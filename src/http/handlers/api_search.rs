use laravel::prelude::*;
use serde_json::{Value, json};

use crate::agent::search::search_messages;

#[laravel::query]
pub struct SearchQuery {
    #[default]
    pub q: String,
    pub bot_id: Option<i64>,
}

pub async fn index(Query(query): Query<SearchQuery>) -> laravel::Result<Json<Value>> {
    let hits = search_messages(&query.q, query.bot_id, 20).await?;

    Ok(Json(json!({
        "query": query.q,
        "hits": hits,
    })))
}
