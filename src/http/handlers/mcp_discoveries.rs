use laravel::container::Inject;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::agent::mcp::McpManager;
use crate::models::McpInstance;

pub async fn store(mcp_instance: McpInstance, mcp: Inject<McpManager>) -> laravel::Result<Json<Value>> {
    match mcp.discover_tools(&mcp_instance).await {
        Ok(tools) => Ok(Json(json!({
            "instance": mcp_instance.name,
            "tools": tools,
        }))),
        Err(error) => Ok(Json(json!({
            "instance": mcp_instance.name,
            "tools": [],
            "error": error.to_string(),
        }))),
    }
}
