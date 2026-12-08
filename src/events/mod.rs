use laravel::event::Event;
use laravel::queue::Queueable;

use crate::models::ApprovalStatus;

#[derive(Event, Queueable)]
#[event(broadcast(private = "pulse.workspace", immediately))]
pub struct ApprovalRequested {
    pub approval_id: i64,
    pub bot_id: i64,
    pub thread_id: Option<i64>,
    pub tool_name: String,
    pub tool_args_json: String,
}

#[derive(Event)]
#[event(broadcast(private = "pulse.workspace", immediately))]
pub struct ApprovalResolved {
    pub approval_id: i64,
    pub bot_id: i64,
    pub thread_id: Option<i64>,
    pub tool_name: String,
    pub status: ApprovalStatus,
}

#[derive(Event)]
#[event(broadcast(private = "pulse.workspace", immediately))]
pub struct ThreadDelta {
    pub thread_id: i64,
    pub bot_id: i64,
    pub delta: String,
}

#[derive(Event)]
#[event(broadcast(private = "pulse.workspace", immediately))]
pub struct ThreadToolCompleted {
    pub thread_id: i64,
    pub bot_id: i64,
    pub tool_name: String,
}

#[derive(Event, Queueable)]
#[event(broadcast(private = "pulse.workspace", immediately))]
pub struct ThreadCompleted {
    pub thread_id: i64,
    pub bot_id: i64,
    pub message_id: i64,
    pub input_tokens: i64,
    pub cached_tokens: i64,
    pub output_tokens: i64,
    pub cost_usd_micros: i64,
}

#[derive(Event)]
#[event(broadcast(private = "pulse.workspace", immediately))]
pub struct ThreadFailed {
    pub thread_id: i64,
    pub bot_id: i64,
    pub error: String,
}

#[derive(Event)]
#[event(broadcast(private = "pulse.workspace", immediately))]
pub struct RoutineTriggered {
    pub routine_id: i64,
    pub bot_id: i64,
    pub thread_id: i64,
}
