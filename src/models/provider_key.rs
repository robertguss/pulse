use laravel::crypt::Encrypted;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Openrouter,
    Anthropic,
    Openai,
    Google,
    Custom,
}

impl ProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Openrouter => "openrouter",
            Self::Anthropic => "anthropic",
            Self::Openai => "openai",
            Self::Google => "google",
            Self::Custom => "custom",
        }
    }

    pub fn from_name(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "openrouter" => Some(Self::Openrouter),
            "anthropic" => Some(Self::Anthropic),
            "openai" => Some(Self::Openai),
            "google" | "gemini" => Some(Self::Google),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }
}

#[model]
pub struct ProviderKey {
    pub id: i64,
    pub provider: ProviderKind,
    pub label: String,
    pub base_url: Option<String>,
    #[serde(skip)]
    pub api_key: Encrypted<String>,
    #[default]
    pub enabled: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(ProviderKey)]
pub struct ProviderKeyFactory;

impl ProviderKeyFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ProviderKey> {
        create!(ProviderKey {
            provider: ProviderKind::Openrouter,
            label: format!("Key {}", fake.word()),
            base_url: None::<String>,
            api_key: "sk-or-test-key",
            enabled: true,
        })
    }
}
