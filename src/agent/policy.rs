use laravel::model::{create, update};

use crate::agent::tools::is_builtin_tool;
use crate::models::{Bot, BotMcpGrant, McpInstance, ToolPolicy, ToolPolicyLevel};

pub fn parse_mcp_tool_name(qualified: &str) -> Option<(&str, &str)> {
    let (instance, raw) = qualified.split_once("__")?;
    if instance.is_empty() || raw.is_empty() {
        return None;
    }
    Some((instance, raw))
}

pub fn evaluate_tool_policy(
    bot: &Bot,
    qualified_tool_name: &str,
    grants: &[BotMcpGrant],
    instances: &[McpInstance],
    overrides: &[ToolPolicy],
) -> ToolPolicyLevel {
    if is_builtin_tool(qualified_tool_name) {
        let enabled = bot.enabled_builtins();
        if !enabled.iter().any(|name| name == qualified_tool_name) {
            return ToolPolicyLevel::Block;
        }

        if let Some(policy) = overrides
            .iter()
            .find(|item| item.bot_id == bot.id && item.tool_name == qualified_tool_name)
        {
            return policy.policy;
        }

        return ToolPolicyLevel::Allow;
    }

    let Some((instance_name, _)) = parse_mcp_tool_name(qualified_tool_name) else {
        return ToolPolicyLevel::Block;
    };

    let Some(instance) = instances.iter().find(|item| item.enabled && item.name == instance_name) else {
        return ToolPolicyLevel::Block;
    };

    let Some(grant) = grants
        .iter()
        .find(|item| item.bot_id == bot.id && item.mcp_instance_id == instance.id)
    else {
        return ToolPolicyLevel::Block;
    };

    if let Some(policy) = overrides
        .iter()
        .find(|item| item.bot_id == bot.id && item.tool_name == qualified_tool_name)
    {
        return policy.policy;
    }

    grant.default_policy
}

pub async fn upsert_tool_policy(bot_id: i64, tool_name: &str, policy: ToolPolicyLevel) -> laravel::Result<ToolPolicy> {
    let existing = ToolPolicy::query()
        .filter(ToolPolicy::bot_id.eq(bot_id) & ToolPolicy::tool_name.eq(tool_name))
        .first()
        .await?;

    if let Some(mut row) = existing {
        update!(row { policy }).await?;
        Ok(row)
    } else {
        let created = create!(ToolPolicy {
            bot_id,
            tool_name: tool_name.to_owned(),
            policy,
        })
        .await?;
        Ok(created)
    }
}
