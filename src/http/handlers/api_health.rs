use laravel::prelude::*;
use laravel::task;
use serde_json::{Value, json};

use crate::models::{Approval, ApprovalStatus, Bot, McpInstance, ProviderKey, PushSubscription, Routine, Thread};

pub async fn show() -> laravel::Result<Json<Value>> {
    let (bots, pending_approvals, threads, providers, mcp_instances, routines, push_subscriptions) = task::try_join!(
        Bot::query().count(),
        Approval::query()
            .filter(Approval::status.eq(ApprovalStatus::Pending))
            .count(),
        Thread::query().count(),
        ProviderKey::query().filter(ProviderKey::enabled.eq(true)).count(),
        McpInstance::query().filter(McpInstance::enabled.eq(true)).count(),
        Routine::query().filter(Routine::enabled.eq(true)).count(),
        PushSubscription::query().count(),
    )?;

    Ok(Json(json!({
        "app": "pulse",
        "laravel": laravel::VERSION,
        "bots": bots,
        "pending_approvals": pending_approvals,
        "threads": threads,
        "providers": providers,
        "mcp_instances": mcp_instances,
        "routines": routines,
        "push_subscriptions": push_subscriptions,
    })))
}
