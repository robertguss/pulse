use laravel::prelude::*;

use crate::agent::policy::upsert_tool_policy;
use crate::models::{Bot, ToolPolicy, ToolPolicyLevel};

#[laravel::input]
#[validate(anyone)]
pub struct StoreToolPolicy {
    #[validate(required, max_length(160))]
    pub tool_name: String,
    pub policy: ToolPolicyLevel,
}

pub async fn store(bot: Bot, Valid(input): Valid<StoreToolPolicy>) -> laravel::Result<Redirect> {
    upsert_tool_policy(bot.id, input.tool_name.trim(), input.policy).await?;

    Ok(Redirect::to(format!("/?bot={}&tab=tools", bot.slug))
        .with("status", format!("Saved tool policy for {}.", input.tool_name)))
}

pub async fn destroy(policy: ToolPolicy) -> laravel::Result<Redirect> {
    let bot = Bot::find_or_fail(policy.bot_id).await?;
    policy.delete().await?;

    Ok(Redirect::to(format!("/?bot={}&tab=tools", bot.slug)).with("status", "Removed tool policy override."))
}
