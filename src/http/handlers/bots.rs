use laravel::model::create;
use laravel::prelude::*;

use crate::http::handlers::dashboard;
use crate::models::Bot;

#[laravel::input(fills = Bot)]
#[validate(anyone)]
pub struct StoreBot {
    #[validate(required, max_length(64), unique(Bot::slug))]
    pub slug: String,
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[validate(required, max_length(16))]
    pub avatar_emoji: String,
    #[validate(required, max_length(64))]
    pub default_provider: String,
    #[validate(required, max_length(128))]
    pub default_model: String,
}

pub async fn store(Valid(input): Valid<StoreBot>) -> laravel::Result<Redirect> {
    let bot = create!(Bot { ..input }).await?;

    Ok(redirect!(dashboard::index).with("status", format!("Created {} bot.", bot.name)))
}
