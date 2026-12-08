use laravel::prelude::*;
use laravel::workflow::{self, Resumed};

use crate::http::handlers::dashboard;
use crate::models::Approval;
use crate::workflows::ApprovalDecision;

#[laravel::input]
#[validate(anyone)]
pub struct StoreApprovalDecision {
    pub decision: ApprovalDecision,
}

pub async fn store(approval: Approval, Valid(input): Valid<StoreApprovalDecision>) -> laravel::Result<Redirect> {
    let resumed = workflow::resume(approval.resume_token.clone(), input.decision).await?;

    if resumed == Resumed::NotFound {
        return Ok(redirect!(dashboard::index).with("status", "Approval was already decided."));
    }

    Ok(redirect!(dashboard::index).with("status", "Approval decision sent."))
}
