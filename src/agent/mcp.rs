use std::collections::HashMap;
use std::time::Duration;

use http::header::{HeaderName, HeaderValue};
use rmcp::ServiceExt;
use rmcp::model::CallToolRequestParams;
use rmcp::service::{RoleClient, RunningService};
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::transport::{StreamableHttpClientTransport, TokioChildProcess};
use serde_json::{Map, Value};
use thiserror::Error;
use tokio::process::Command;

use crate::agent::mcp_oauth::{ensure_fresh_access_token, is_internal_secret_key};
use crate::agent::tools::ToolDefinition;
use crate::models::{McpInstance, McpTransport};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const CALL_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Debug, Error)]
pub enum McpError {
    #[error("failed to start MCP transport: {0}")]
    Transport(String),
    #[error("MCP handshake failed: {0}")]
    Connect(String),
    #[error("MCP request failed: {0}")]
    Request(String),
    #[error("MCP operation timed out")]
    Timeout,
    #[error("invalid HTTP header '{0}'")]
    InvalidHeader(String),
}

#[derive(Clone, Default)]
pub struct McpManager;

impl McpManager {
    pub fn new() -> Self {
        Self
    }

    pub async fn discover_tools(&self, instance: &McpInstance) -> Result<Vec<ToolDefinition>, McpError> {
        let client = connect_client(instance).await?;

        let tools_res = tokio::time::timeout(CALL_TIMEOUT, client.list_all_tools())
            .await
            .map_err(|_| McpError::Timeout)?
            .map_err(|e| McpError::Request(e.to_string()));

        let _ = client.cancel().await;
        let tools = tools_res?;

        let definitions = tools
            .into_iter()
            .map(|tool| ToolDefinition {
                name: format!("{}__{}", instance.name, tool.name),
                description: tool
                    .description
                    .map(|d| d.into_owned())
                    .unwrap_or_else(|| format!("Tool {} from {}", tool.name, instance.label)),
                input_schema: Value::Object((*tool.input_schema).clone()),
            })
            .collect();

        Ok(definitions)
    }

    pub async fn call_tool(
        &self,
        instance: &McpInstance,
        raw_tool_name: &str,
        arguments: Value,
    ) -> Result<String, McpError> {
        let client = connect_client(instance).await?;

        let mut params = CallToolRequestParams::new(raw_tool_name.to_owned());
        if let Value::Object(map) = arguments {
            params = params.with_arguments(map);
        } else if !arguments.is_null() {
            let mut map = Map::new();
            map.insert("input".to_owned(), arguments);
            params = params.with_arguments(map);
        }

        let call_res = tokio::time::timeout(CALL_TIMEOUT, client.call_tool(params))
            .await
            .map_err(|_| McpError::Timeout)?
            .map_err(|e| McpError::Request(e.to_string()));

        let _ = client.cancel().await;
        let result = call_res?;

        let mut parts = Vec::new();
        for content in result.content {
            if let Some(text) = content.as_text() {
                parts.push(text.text.clone());
            } else if let Ok(json) = serde_json::to_string(&content) {
                parts.push(json);
            }
        }

        let output = if parts.is_empty() {
            serde_json::to_string(&result.structured_content).unwrap_or_else(|_| "ok".to_owned())
        } else {
            parts.join("\n")
        };

        if result.is_error.unwrap_or(false) {
            return Err(McpError::Request(output));
        }

        Ok(output)
    }
}

async fn connect_client(instance: &McpInstance) -> Result<RunningService<RoleClient, ()>, McpError> {
    match instance.transport {
        McpTransport::Stdio => {
            let mut cmd = Command::new(&instance.command_or_url);
            cmd.args(instance.parsed_args())
                .envs(instance.secrets_json.iter())
                .kill_on_drop(true);

            let transport = TokioChildProcess::new(cmd).map_err(|e| McpError::Transport(e.to_string()))?;

            tokio::time::timeout(CONNECT_TIMEOUT, ().serve(transport))
                .await
                .map_err(|_| McpError::Timeout)?
                .map_err(|e| McpError::Connect(e.to_string()))
        }
        McpTransport::StreamableHttp => {
            let active = ensure_fresh_access_token(instance)
                .await
                .map_err(|e| McpError::Connect(e.to_string()))?;
            let mut config = StreamableHttpClientTransportConfig::with_uri(active.command_or_url.clone());

            let header_entries: Vec<(&String, &String)> = active
                .secrets_json
                .iter()
                .filter(|(name, _)| !is_internal_secret_key(name))
                .collect();

            if !header_entries.is_empty() {
                let mut custom_headers = HashMap::with_capacity(header_entries.len());
                for (name, value) in header_entries {
                    let header_name =
                        HeaderName::try_from(name.as_str()).map_err(|_| McpError::InvalidHeader(name.clone()))?;
                    let header_value =
                        HeaderValue::try_from(value.as_str()).map_err(|_| McpError::InvalidHeader(name.clone()))?;
                    custom_headers.insert(header_name, header_value);
                }
                config = config.custom_headers(custom_headers);
            }

            let transport = StreamableHttpClientTransport::from_config(config);

            tokio::time::timeout(CONNECT_TIMEOUT, ().serve(transport))
                .await
                .map_err(|_| McpError::Timeout)?
                .map_err(|e| McpError::Connect(e.to_string()))
        }
    }
}
