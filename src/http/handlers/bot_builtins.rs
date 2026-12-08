use laravel::model::update;
use laravel::prelude::*;

use crate::agent::tools::ALL_BUILTIN_TOOLS;
use crate::models::Bot;

#[laravel::input]
#[validate(anyone)]
pub struct UpdateBotBuiltins {
    #[validate(max_length(1000))]
    pub builtins_csv: Option<String>,
}

pub async fn update(mut bot: Bot, Valid(input): Valid<UpdateBotBuiltins>) -> laravel::Result<Redirect> {
    let mut allowed: Vec<&str> = input
        .builtins_csv
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|name| ALL_BUILTIN_TOOLS.contains(name))
        .collect();
    allowed.sort_unstable();
    allowed.dedup();

    update!(bot {
        enabled_builtins_json: serde_json::to_string(&allowed)?,
    })
    .await?;

    Ok(Redirect::to(format!("/?bot={}&tab=tools", bot.slug))
        .with("status", format!("Updated built-in tools for {}.", bot.name)))
}
