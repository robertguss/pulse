use laravel::model::{Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Approval, Thread};

#[model]
pub struct Bot {
    pub id: i64,
    pub slug: String,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub avatar_emoji: String,
    #[default]
    pub default_provider: String,
    #[default]
    pub default_model: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub approvals: HasMany<Approval>,
    #[has_many]
    pub threads: HasMany<Thread>,
}

#[factory(Bot)]
pub struct BotFactory;

impl BotFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Bot> {
        let slug = fake.unique().slug();

        create!(Bot {
            slug: slug.clone(),
            name: format!("Bot {slug}"),
            description: Some("Specialist assistant".to_owned()),
            avatar_emoji: "🤖",
            default_provider: "openrouter",
            default_model: "anthropic/claude-sonnet-4",
        })
    }
}
