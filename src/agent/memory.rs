use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::fs;

#[derive(Debug, Error)]
pub enum MemoryError {
    #[error("invalid bot slug: {0}")]
    InvalidSlug(String),
    #[error("memory I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotMemory {
    pub slug: String,
    pub soul_md: String,
    pub memory_md: String,
}

#[derive(Clone, Debug)]
pub struct MemoryStore {
    root: PathBuf,
}

impl MemoryStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn default_root() -> PathBuf {
        std::env::var("PULSE_AGENTS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("storage/agents"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn validate_slug(slug: &str) -> Result<(), MemoryError> {
        let valid = !slug.is_empty()
            && slug.len() <= 64
            && slug
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');

        if !valid {
            return Err(MemoryError::InvalidSlug(slug.to_owned()));
        }

        Ok(())
    }

    pub fn user_md_path(&self) -> PathBuf {
        self.root.join("USER.md")
    }

    pub fn bot_dir(&self, slug: &str) -> Result<PathBuf, MemoryError> {
        Self::validate_slug(slug)?;
        Ok(self.root.join("bots").join(slug))
    }

    pub fn bot_workspace_dir(&self, slug: &str) -> Result<PathBuf, MemoryError> {
        Ok(self.bot_dir(slug)?.join("workspace"))
    }

    pub async fn read_user_md(&self) -> Result<String, MemoryError> {
        fs::create_dir_all(&self.root).await?;
        let path = self.user_md_path();

        if !fs::try_exists(&path).await? {
            let default_content = default_user_md();
            fs::write(&path, default_content).await?;
            return Ok(default_content.to_owned());
        }

        Ok(fs::read_to_string(&path).await?)
    }

    pub async fn write_user_md(&self, content: &str) -> Result<(), MemoryError> {
        fs::create_dir_all(&self.root).await?;
        fs::write(self.user_md_path(), content).await?;
        Ok(())
    }

    pub async fn read_bot_memory(
        &self,
        slug: &str,
        bot_name: &str,
        description: Option<&str>,
    ) -> Result<BotMemory, MemoryError> {
        let dir = self.bot_dir(slug)?;
        let workspace = dir.join("workspace");
        fs::create_dir_all(&workspace).await?;

        let soul_path = dir.join("SOUL.md");
        let memory_path = dir.join("MEMORY.md");

        let soul_md = if fs::try_exists(&soul_path).await? {
            fs::read_to_string(&soul_path).await?
        } else {
            let content = default_soul_md(bot_name, description);
            fs::write(&soul_path, &content).await?;
            content
        };

        let memory_md = if fs::try_exists(&memory_path).await? {
            fs::read_to_string(&memory_path).await?
        } else {
            let content = default_memory_md(bot_name);
            fs::write(&memory_path, &content).await?;
            content
        };

        Ok(BotMemory {
            slug: slug.to_owned(),
            soul_md,
            memory_md,
        })
    }

    pub async fn write_bot_memory(&self, slug: &str, soul_md: &str, memory_md: &str) -> Result<(), MemoryError> {
        let dir = self.bot_dir(slug)?;
        fs::create_dir_all(dir.join("workspace")).await?;
        fs::write(dir.join("SOUL.md"), soul_md).await?;
        fs::write(dir.join("MEMORY.md"), memory_md).await?;
        Ok(())
    }
}

pub fn build_system_prompt(bot_name: &str, user_md: &str, soul_md: &str, memory_md: &str) -> String {
    format!(
        "You are {bot_name}, a dedicated personal AI specialist running inside Pulse.\n\n\
         # Role & Operating Principles (SOUL.md)\n{}\n\n\
         # Owner Profile (USER.md)\n{}\n\n\
         # Bot Memory (MEMORY.md)\n{}",
        soul_md.trim(),
        user_md.trim(),
        memory_md.trim(),
    )
}

fn default_user_md() -> &'static str {
    "# Owner Profile\n\n- Name:\n- Timezone:\n- Communication style: concise, direct, honest.\n"
}

fn default_soul_md(bot_name: &str, description: Option<&str>) -> String {
    let role = description
        .filter(|value| !value.trim().is_empty())
        .unwrap_or("Handle requests in your domain thoroughly and concisely.");

    format!(
        "# {bot_name}\n\n## Mission\n{role}\n\n## Boundaries\n- Never fabricate facts or tool results.\n- Ask for confirmation before taking irreversible external actions.\n"
    )
}

fn default_memory_md(bot_name: &str) -> String {
    format!("# {bot_name} Memory\n\n- Key preferences and recurring context live here.\n")
}
