use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Bot, Message};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ThreadSource {
    Chat,
    Routine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ThreadStatus {
    Idle,
    Running,
    AwaitingApproval,
    Failed,
}

#[model]
pub struct Thread {
    pub id: i64,
    pub bot_id: i64,
    pub routine_id: Option<i64>,
    pub title: String,
    #[default]
    pub source: ThreadSource,
    pub provider_override: Option<String>,
    pub model_override: Option<String>,
    #[default]
    pub status: ThreadStatus,
    pub last_message_at: Option<Timestamp>,
    pub compacted_summary: Option<String>,
    pub compacted_through_message_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub bot: BelongsTo<Bot>,
    #[has_many]
    pub messages: HasMany<Message>,
}

#[factory(Thread)]
pub struct ThreadFactory;

impl ThreadFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Thread> {
        create!(Thread {
            bot: Bot::factory(),
            routine_id: None::<i64>,
            title: fake.sentence(),
            source: ThreadSource::Chat,
            provider_override: None::<String>,
            model_override: None::<String>,
            status: ThreadStatus::Idle,
            last_message_at: None::<Timestamp>,
            compacted_summary: None::<String>,
            compacted_through_message_id: None::<i64>,
        })
    }
}
