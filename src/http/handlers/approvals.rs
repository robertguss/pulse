use laravel::prelude::*;

use crate::http::handlers::dashboard;
use crate::models::Bot;
use crate::workflows::ToolApprovalWorkflow;

#[laravel::input]
#[validate(anyone)]
pub struct StoreApproval {
    #[validate(exists(Bot::id))]
    pub bot_id: i64,
    #[validate(required, max_length(120))]
    pub tool_name: String,
    #[validate(required, max_length(4000))]
    pub tool_args_json: String,
}

pub async fn store(Valid(input): Valid<StoreApproval>) -> laravel::Result<Redirect> {
    ToolApprovalWorkflow {
        bot_id: input.bot_id,
        tool_name: input.tool_name,
        tool_args_json: input.tool_args_json,
    }
    .start()
    .await?;

    Ok(redirect!(dashboard::index).with("status", "Approval workflow dispatched."))
}
