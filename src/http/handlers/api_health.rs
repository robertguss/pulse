use laravel::prelude::*;
use laravel::task;
use serde_json::{Value, json};

use crate::models::{Approval, ApprovalStatus, Bot};

pub async fn show() -> laravel::Result<Json<Value>> {
    let (bots, pending_approvals) = task::try_join!(
        Bot::query().count(),
        Approval::query()
            .filter(Approval::status.eq(ApprovalStatus::Pending))
            .count(),
    )?;

    Ok(Json(json!({
        "app": "pulse",
        "laravel": laravel::VERSION,
        "bots": bots,
        "pending_approvals": pending_approvals,
    })))
}
