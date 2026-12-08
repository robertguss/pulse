use std::collections::BTreeMap;

use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::task;

use crate::agent::guardrails::guardrail_status;
use crate::agent::mcp_oauth::{McpOAuthStatus, is_internal_secret_key, oauth_status};
use crate::agent::memory::MemoryStore;
use crate::agent::spend::summarize_spend;
use crate::agent::tools::ALL_BUILTIN_TOOLS;
use crate::models::{
    Approval, Bot, BotMcpGrant, McpInstance, Message, ProviderKey, PushSubscription, Routine, Thread, ToolPolicy,
};

#[laravel::query]
pub struct DashboardQuery {
    pub bot: Option<String>,
    pub thread: Option<i64>,
    pub tab: Option<String>,
}

pub async fn index(Query(query): Query<DashboardQuery>, memory: Inject<MemoryStore>) -> laravel::Result<Page> {
    let (bots, approvals, provider_keys, mcp_instances, push_subscriptions, spend, guardrails, user_md) = task::try_join!(
        Bot::query().order_by(Bot::id.asc()).get(),
        Approval::query()
            .with(Approval::bot)
            .order_by(Approval::id.desc())
            .limit(25)
            .get(),
        ProviderKey::query().order_by(ProviderKey::id.desc()).get(),
        McpInstance::query().order_by(McpInstance::id.asc()).get(),
        PushSubscription::query().order_by(PushSubscription::id.desc()).get(),
        summarize_spend(),
        guardrail_status(),
        async { memory.read_user_md().await.map_err(laravel::Error::from) },
    )?;

    let active_bot = query
        .bot
        .as_deref()
        .and_then(|slug| bots.iter().find(|b| b.slug == slug))
        .or_else(|| bots.first())
        .cloned();

    let (threads, routines, bot_memory, bot_grants, tool_policies) = match &active_bot {
        Some(bot) => {
            let bot_id = bot.id;
            let slug = bot.slug.clone();
            let name = bot.name.clone();
            let description = bot.description.clone();
            let memory_ref = &memory;

            let (threads, routines, bot_memory, bot_grants, tool_policies) = task::try_join!(
                Thread::query()
                    .filter(Thread::bot_id.eq(bot_id))
                    .order_by(Thread::last_message_at.desc())
                    .order_by(Thread::id.desc())
                    .limit(50)
                    .get(),
                Routine::query()
                    .filter(Routine::bot_id.eq(bot_id))
                    .order_by(Routine::id.desc())
                    .get(),
                async move {
                    memory_ref
                        .read_bot_memory(&slug, &name, description.as_deref())
                        .await
                        .map_err(laravel::Error::from)
                },
                BotMcpGrant::query()
                    .with(BotMcpGrant::mcp_instance)
                    .filter(BotMcpGrant::bot_id.eq(bot_id))
                    .order_by(BotMcpGrant::id.asc())
                    .get(),
                ToolPolicy::query()
                    .filter(ToolPolicy::bot_id.eq(bot_id))
                    .order_by(ToolPolicy::tool_name.asc())
                    .get(),
            )?;

            (threads, routines, Some(bot_memory), bot_grants, tool_policies)
        }
        None => (Vec::new(), Vec::new(), None, Vec::new(), Vec::new()),
    };

    let active_thread = query
        .thread
        .and_then(|id| threads.iter().find(|t| t.id == id))
        .or_else(|| threads.first())
        .cloned();

    let messages = match &active_thread {
        Some(thread) => {
            Message::query()
                .filter(Message::thread_id.eq(thread.id))
                .order_by(Message::id.asc())
                .get()
                .await?
        }
        None => Vec::new(),
    };

    let active_tab = match query.tab.as_deref() {
        Some("routines" | "memory" | "tools" | "approvals" | "settings") => {
            query.tab.unwrap_or_else(|| "chat".to_owned())
        }
        _ => "chat".to_owned(),
    };

    let mcp_secret_keys: BTreeMap<i64, Vec<String>> = mcp_instances
        .iter()
        .map(|instance| {
            let visible_keys = instance
                .secrets_json
                .keys()
                .filter(|key| !is_internal_secret_key(key))
                .cloned()
                .collect();
            (instance.id, visible_keys)
        })
        .collect();

    let mcp_oauth_status: BTreeMap<i64, McpOAuthStatus> = mcp_instances
        .iter()
        .map(|instance| (instance.id, oauth_status(instance)))
        .collect();

    Ok(inertia::render(
        "Dashboard",
        props! {
            bots,
            activeBot => active_bot,
            threads,
            routines,
            activeThread => active_thread,
            messages,
            userMd => user_md,
            botMemory => bot_memory,
            approvals,
            providerKeys => provider_keys,
            mcpInstances => mcp_instances,
            mcpSecretKeys => mcp_secret_keys,
            mcpOAuthStatus => mcp_oauth_status,
            pushSubscriptions => push_subscriptions,
            botGrants => bot_grants,
            toolPolicies => tool_policies,
            allBuiltins => ALL_BUILTIN_TOOLS,
            spend,
            guardrails,
            activeTab => active_tab,
        },
    ))
}
