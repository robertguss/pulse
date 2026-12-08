use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::Thread;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MessageRole {
    User,
    Assistant,
    Tool,
}

#[model]
pub struct Message {
    pub id: i64,
    pub thread_id: i64,
    pub role: MessageRole,
    pub content_md: String,
    pub provider: Option<String>,
    pub model: Option<String>,
    #[default]
    pub input_tokens: i64,
    #[default]
    pub cached_tokens: i64,
    #[default]
    pub output_tokens: i64,
    #[default]
    pub cost_usd_micros: i64,
    pub error_text: Option<String>,
    pub tool_calls_json: Option<String>,
    pub tool_call_id: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub thread: BelongsTo<Thread>,
}

#[factory(Message)]
pub struct MessageFactory;

impl MessageFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Message> {
        create!(Message {
            thread: Thread::factory(),
            role: MessageRole::User,
            content_md: fake.paragraph(),
            provider: None::<String>,
            model: None::<String>,
            input_tokens: 0,
            cached_tokens: 0,
            output_tokens: 0,
            cost_usd_micros: 0,
            error_text: None::<String>,
            tool_calls_json: None::<String>,
            tool_call_id: None::<String>,
        })
    }
}
