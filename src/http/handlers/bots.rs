use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::agent::memory::MemoryStore;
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

#[laravel::input]
#[validate(anyone)]
pub struct UpdateBot {
    #[validate(max_length(120))]
    pub name: Option<String>,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[validate(required, max_length(64))]
    pub default_provider: String,
    #[validate(required, max_length(128))]
    pub default_model: String,
}

pub async fn store(Valid(input): Valid<StoreBot>) -> laravel::Result<Redirect> {
    if MemoryStore::validate_slug(&input.slug).is_err() {
        invalid!(slug => "Slug may only contain lowercase letters, numbers, hyphens, and underscores.");
    }

    let bot = create!(Bot { ..input }).await?;

    Ok(Redirect::to(format!("/?bot={}", bot.slug)).with("status", format!("Created {} bot.", bot.name)))
}

pub async fn update(mut bot: Bot, Valid(input): Valid<UpdateBot>) -> laravel::Result<Redirect> {
    let next_name = input
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| bot.name.clone());

    let next_description = match input.description {
        Some(value) => {
            let trimmed = value.trim().to_owned();
            if trimmed.is_empty() { None } else { Some(trimmed) }
        }
        None => bot.description.clone(),
    };

    update!(bot {
        name: next_name,
        description: next_description,
        default_provider: input.default_provider.trim().to_owned(),
        default_model: input.default_model.trim().to_owned(),
    })
    .await?;

    Ok(Redirect::to(format!("/?bot={}", bot.slug)).with("status", format!("Updated {} defaults.", bot.name)))
}
