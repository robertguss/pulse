use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::Bot;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    Pending,
    Approved,
    Denied,
}

#[model]
pub struct Approval {
    pub id: i64,
    pub bot_id: i64,
    pub thread_id: Option<i64>,
    pub workflow_run_id: String,
    pub resume_token: String,
    pub tool_name: String,
    pub tool_args_json: String,
    #[default]
    pub status: ApprovalStatus,
    pub decided_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub bot: BelongsTo<Bot>,
}

#[factory(Approval)]
pub struct ApprovalFactory;

impl ApprovalFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Approval> {
        let token = format!("pulse.approval.{}", fake.uuid());

        create!(Approval {
            bot: Bot::factory(),
            thread_id: None::<i64>,
            workflow_run_id: fake.uuid().to_string(),
            resume_token: token,
            tool_name: "slack.post_message",
            tool_args_json: r##"{"channel":"#general","text":"Status update"}"##,
            status: ApprovalStatus::Pending,
            decided_at: None::<Timestamp>,
        })
    }
}
