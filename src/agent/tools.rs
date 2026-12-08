use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;
use tokio::fs;

use crate::agent::memory::{MemoryError, MemoryStore};

pub const ALL_BUILTIN_TOOLS: &[&str] = &[
    "memory_read",
    "memory_write",
    "workspace_list",
    "workspace_read",
    "workspace_write",
];

#[derive(Debug, Error)]
pub enum ToolError {
    #[error("unknown built-in tool: {0}")]
    UnknownBuiltin(String),
    #[error("invalid tool argument: {0}")]
    InvalidArgument(String),
    #[error("path escapes bot workspace: {0}")]
    PathEscape(String),
    #[error("memory error: {0}")]
    Memory(#[from] MemoryError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolCallRequest {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

pub fn is_builtin_tool(name: &str) -> bool {
    ALL_BUILTIN_TOOLS.contains(&name)
}

pub fn builtin_tool_definitions(enabled: &[String]) -> Vec<ToolDefinition> {
    ALL_BUILTIN_TOOLS
        .iter()
        .filter(|name| enabled.iter().any(|item| item == **name))
        .map(|name| match *name {
            "memory_read" => ToolDefinition {
                name: "memory_read".to_owned(),
                description: "Read this bot's curated MEMORY.md file.".to_owned(),
                input_schema: json!({
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }),
            },
            "memory_write" => ToolDefinition {
                name: "memory_write".to_owned(),
                description: "Replace or append curated long-term notes in this bot's MEMORY.md.".to_owned(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "mode": { "type": "string", "enum": ["append", "replace"] },
                        "content": { "type": "string" }
                    },
                    "required": ["content"],
                    "additionalProperties": false
                }),
            },
            "workspace_list" => ToolDefinition {
                name: "workspace_list".to_owned(),
                description: "List files inside this bot's isolated workspace directory.".to_owned(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "subpath": { "type": "string" }
                    },
                    "additionalProperties": false
                }),
            },
            "workspace_read" => ToolDefinition {
                name: "workspace_read".to_owned(),
                description: "Read a UTF-8 file inside this bot's isolated workspace.".to_owned(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" }
                    },
                    "required": ["path"],
                    "additionalProperties": false
                }),
            },
            "workspace_write" => ToolDefinition {
                name: "workspace_write".to_owned(),
                description: "Write a UTF-8 file inside this bot's isolated workspace.".to_owned(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "content": { "type": "string" }
                    },
                    "required": ["path", "content"],
                    "additionalProperties": false
                }),
            },
            _ => unreachable!(),
        })
        .collect()
}

pub async fn execute_builtin_tool(
    memory: &MemoryStore,
    bot_slug: &str,
    bot_name: &str,
    tool_name: &str,
    arguments: &Value,
) -> Result<String, ToolError> {
    match tool_name {
        "memory_read" => {
            let mem = memory.read_bot_memory(bot_slug, bot_name, None).await?;
            Ok(mem.memory_md)
        }
        "memory_write" => {
            let content = arguments
                .get("content")
                .and_then(Value::as_str)
                .ok_or_else(|| ToolError::InvalidArgument("missing string field 'content'".into()))?;
            let mode = arguments.get("mode").and_then(Value::as_str).unwrap_or("append");

            let current = memory.read_bot_memory(bot_slug, bot_name, None).await?;
            let next_memory = match mode {
                "replace" => content.to_owned(),
                _ => {
                    let trimmed = current.memory_md.trim_end();
                    if trimmed.is_empty() {
                        content.to_owned()
                    } else {
                        format!("{trimmed}\n{content}\n")
                    }
                }
            };

            memory
                .write_bot_memory(bot_slug, &current.soul_md, &next_memory)
                .await?;
            Ok(format!("Updated MEMORY.md ({mode})."))
        }
        "workspace_list" => {
            let workspace = memory.bot_workspace_dir(bot_slug)?;
            fs::create_dir_all(&workspace).await?;
            let subpath = arguments.get("subpath").and_then(Value::as_str).unwrap_or("");
            let target = resolve_workspace_path(&workspace, subpath)?;

            if !fs::try_exists(&target).await? {
                return Ok("[]".to_owned());
            }

            let mut entries = fs::read_dir(&target).await?;
            let mut names = Vec::new();
            while let Some(entry) = entries.next_entry().await? {
                let file_name = entry.file_name().to_string_lossy().into_owned();
                let is_dir = entry.file_type().await?.is_dir();
                names.push(if is_dir { format!("{file_name}/") } else { file_name });
            }
            names.sort();
            Ok(serde_json::to_string(&names).unwrap_or_else(|_| "[]".to_owned()))
        }
        "workspace_read" => {
            let workspace = memory.bot_workspace_dir(bot_slug)?;
            fs::create_dir_all(&workspace).await?;
            let rel = arguments
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| ToolError::InvalidArgument("missing string field 'path'".into()))?;
            let target = resolve_workspace_path(&workspace, rel)?;
            let contents = fs::read_to_string(&target).await?;
            Ok(contents)
        }
        "workspace_write" => {
            let workspace = memory.bot_workspace_dir(bot_slug)?;
            fs::create_dir_all(&workspace).await?;
            let rel = arguments
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| ToolError::InvalidArgument("missing string field 'path'".into()))?;
            let content = arguments
                .get("content")
                .and_then(Value::as_str)
                .ok_or_else(|| ToolError::InvalidArgument("missing string field 'content'".into()))?;
            let target = resolve_workspace_path(&workspace, rel)?;
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).await?;
            }
            fs::write(&target, content).await?;
            Ok(format!("Wrote {} bytes to {rel}.", content.len()))
        }
        other => Err(ToolError::UnknownBuiltin(other.to_owned())),
    }
}

pub fn resolve_workspace_path(workspace: &Path, relative: &str) -> Result<PathBuf, ToolError> {
    let trimmed = relative.trim();
    if trimmed.is_empty() || trimmed == "." {
        return Ok(workspace.to_path_buf());
    }

    let rel_path = Path::new(trimmed);
    if rel_path.is_absolute() {
        return Err(ToolError::PathEscape(relative.to_owned()));
    }

    let mut clean = PathBuf::new();
    for component in rel_path.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(ToolError::PathEscape(relative.to_owned()));
            }
        }
    }

    Ok(workspace.join(clean))
}
