use laravel::model::{Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Approval, BotMcpGrant, Routine, Thread, ToolPolicy};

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
    #[default]
    pub enabled_builtins_json: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub approvals: HasMany<Approval>,
    #[has_many]
    pub threads: HasMany<Thread>,
    #[has_many]
    pub mcp_grants: HasMany<BotMcpGrant>,
    #[has_many]
    pub tool_policies: HasMany<ToolPolicy>,
    #[has_many]
    pub routines: HasMany<Routine>,
}

impl Bot {
    pub fn enabled_builtins(&self) -> Vec<String> {
        serde_json::from_str(&self.enabled_builtins_json).unwrap_or_default()
    }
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
            enabled_builtins_json: r#"["memory_read","memory_write","workspace_list","workspace_read","workspace_write"]"#,
        })
    }
}
