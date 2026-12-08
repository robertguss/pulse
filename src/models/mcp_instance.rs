use std::collections::BTreeMap;

use laravel::crypt::Encrypted;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::Bot;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum McpTransport {
    Stdio,
    StreamableHttp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ToolPolicyLevel {
    Allow,
    Ask,
    Block,
}

#[model]
pub struct McpInstance {
    pub id: i64,
    pub name: String,
    pub label: String,
    pub transport: McpTransport,
    pub command_or_url: String,
    #[default]
    pub args_json: String,
    #[serde(skip)]
    pub secrets_json: Encrypted<BTreeMap<String, String>>,
    #[default]
    pub enabled: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl McpInstance {
    pub fn parsed_args(&self) -> Vec<String> {
        serde_json::from_str(&self.args_json).unwrap_or_default()
    }
}

#[factory(McpInstance)]
pub struct McpInstanceFactory;

impl McpInstanceFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<McpInstance> {
        let name = fake.unique().slug();

        create!(McpInstance {
            name: name.clone(),
            label: format!("MCP {name}"),
            transport: McpTransport::Stdio,
            command_or_url: "echo",
            args_json: "[]",
            secrets_json: BTreeMap::<String, String>::new(),
            enabled: true,
        })
    }
}

#[model]
pub struct BotMcpGrant {
    pub id: i64,
    pub bot_id: i64,
    pub mcp_instance_id: i64,
    #[default]
    pub default_policy: ToolPolicyLevel,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub bot: BelongsTo<Bot>,
    #[belongs_to]
    pub mcp_instance: BelongsTo<McpInstance>,
}

#[model]
pub struct ToolPolicy {
    pub id: i64,
    pub bot_id: i64,
    pub tool_name: String,
    pub policy: ToolPolicyLevel,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub bot: BelongsTo<Bot>,
}
