use laravel::prelude::*;
use laravel::workflow::{self, Resumed};

use crate::http::handlers::dashboard;
use crate::models::{Approval, Bot};
use crate::workflows::ApprovalDecision;

#[laravel::input]
#[validate(anyone)]
pub struct StoreApprovalDecision {
    pub decision: ApprovalDecision,
}

pub async fn store(approval: Approval, Valid(input): Valid<StoreApprovalDecision>) -> laravel::Result<Redirect> {
    let resumed = workflow::resume(approval.resume_token.clone(), input.decision).await?;
    let status_message = if resumed == Resumed::NotFound {
        "Approval was already decided."
    } else {
        "Approval decision sent."
    };

    if let Some(thread_id) = approval.thread_id {
        let bot = Bot::find_or_fail(approval.bot_id).await?;
        return Ok(Redirect::to(format!("/?bot={}&thread={thread_id}", bot.slug)).with("status", status_message));
    }

    Ok(redirect!(dashboard::index).with("status", status_message))
}
