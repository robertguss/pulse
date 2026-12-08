use std::collections::BTreeMap;

use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::agent::memory::MemoryStore;
use crate::models::{McpInstance, McpTransport};

#[laravel::input]
#[validate(anyone)]
pub struct StoreMcpInstance {
    #[validate(required, max_length(64), unique(McpInstance::name))]
    pub name: String,
    #[validate(required, max_length(120))]
    pub label: String,
    pub transport: McpTransport,
    #[validate(required, max_length(500))]
    pub command_or_url: String,
    #[validate(max_length(4000))]
    pub args_text: Option<String>,
    #[validate(max_length(16000))]
    pub secrets_text: Option<String>,
}

pub async fn store(Valid(input): Valid<StoreMcpInstance>) -> laravel::Result<Redirect> {
    if MemoryStore::validate_slug(&input.name).is_err() {
        invalid!(name => "Instance name may only contain lowercase letters, numbers, hyphens, and underscores.");
    }

    let args: Vec<String> = input
        .args_text
        .as_deref()
        .unwrap_or("")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();

    let mut secrets = BTreeMap::new();
    for line in input.secrets_text.as_deref().unwrap_or("").lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            invalid!(secrets_text => "Each secret line must use KEY=VALUE format.");
        };
        let key = k.trim();
        if key.is_empty() {
            invalid!(secrets_text => "Secret key name cannot be empty.");
        }
        secrets.insert(key.to_owned(), v.trim().to_owned());
    }

    let instance = create!(McpInstance {
        name: input.name,
        label: input.label,
        transport: input.transport,
        command_or_url: input.command_or_url,
        args_json: serde_json::to_string(&args)?,
        secrets_json: secrets,
        enabled: true,
    })
    .await?;

    Ok(Redirect::to("/?tab=tools").with("status", format!("Added MCP instance '{}'.", instance.name)))
}

pub async fn destroy(mcp_instance: McpInstance) -> laravel::Result<Redirect> {
    let name = mcp_instance.name.clone();
    mcp_instance.delete().await?;

    Ok(Redirect::to("/?tab=tools").with("status", format!("Removed MCP instance '{name}'.")))
}
