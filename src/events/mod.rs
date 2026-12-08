use laravel::event::Event;

use crate::models::ApprovalStatus;

#[derive(Event)]
#[event(broadcast(private = "pulse.workspace", immediately))]
pub struct ApprovalRequested {
    pub approval_id: i64,
    pub bot_id: i64,
    pub tool_name: String,
    pub tool_args_json: String,
}

#[derive(Event)]
#[event(broadcast(private = "pulse.workspace", immediately))]
pub struct ApprovalResolved {
    pub approval_id: i64,
    pub bot_id: i64,
    pub tool_name: String,
    pub status: ApprovalStatus,
}
