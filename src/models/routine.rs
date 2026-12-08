use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Bot, Thread};

#[model]
pub struct Routine {
    pub id: i64,
    pub bot_id: i64,
    pub name: String,
    pub schedule_text: String,
    pub schedule_cron: String,
    #[default]
    pub timezone: String,
    pub prompt: String,
    pub provider_override: Option<String>,
    pub model_override: Option<String>,
    #[default]
    pub enabled: bool,
    pub last_run_at: Option<Timestamp>,
    pub next_run_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub bot: BelongsTo<Bot>,
    #[has_many]
    pub threads: HasMany<Thread>,
}

#[factory(Routine)]
pub struct RoutineFactory;

impl RoutineFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Routine> {
        create!(Routine {
            bot: Bot::factory(),
            name: format!("Routine {}", fake.word()),
            schedule_text: "every weekday at 8:00 AM",
            schedule_cron: "0 8 * * 1-5",
            timezone: "America/New_York",
            prompt: "Prepare a concise morning summary.",
            provider_override: None::<String>,
            model_override: None::<String>,
            enabled: true,
            last_run_at: None::<Timestamp>,
            next_run_at: None::<Timestamp>,
        })
    }
}
