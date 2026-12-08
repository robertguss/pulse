use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::{Bot, BotMcpGrant, McpInstance, ToolPolicyLevel};

#[laravel::input]
#[validate(anyone)]
pub struct StoreBotMcpGrant {
    #[validate(exists(McpInstance::id))]
    pub mcp_instance_id: i64,
    pub default_policy: ToolPolicyLevel,
}

pub async fn store(bot: Bot, Valid(input): Valid<StoreBotMcpGrant>) -> laravel::Result<Redirect> {
    let existing = BotMcpGrant::query()
        .filter(BotMcpGrant::bot_id.eq(bot.id) & BotMcpGrant::mcp_instance_id.eq(input.mcp_instance_id))
        .first()
        .await?;

    if let Some(mut grant) = existing {
        update!(grant {
            default_policy: input.default_policy,
        })
        .await?;
    } else {
        create!(BotMcpGrant {
            bot_id: bot.id,
            mcp_instance_id: input.mcp_instance_id,
            default_policy: input.default_policy,
        })
        .await?;
    }

    Ok(Redirect::to(format!("/?bot={}&tab=tools", bot.slug))
        .with("status", format!("Updated MCP access for {}.", bot.name)))
}

pub async fn destroy(grant: BotMcpGrant) -> laravel::Result<Redirect> {
    let bot = Bot::find_or_fail(grant.bot_id).await?;
    grant.delete().await?;

    Ok(Redirect::to(format!("/?bot={}&tab=tools", bot.slug))
        .with("status", format!("Revoked MCP access for {}.", bot.name)))
}
