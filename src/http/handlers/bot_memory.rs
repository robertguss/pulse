use laravel::container::Inject;
use laravel::prelude::*;

use crate::agent::memory::MemoryStore;
use crate::models::Bot;

#[laravel::input]
#[validate(anyone)]
pub struct UpdateBotMemory {
    #[validate(max_length(64000))]
    pub soul_md: Option<String>,
    #[validate(max_length(64000))]
    pub memory_md: Option<String>,
}

pub async fn update(
    bot: Bot,
    memory: Inject<MemoryStore>,
    Valid(input): Valid<UpdateBotMemory>,
) -> laravel::Result<Redirect> {
    let soul_md = input.soul_md.unwrap_or_default();
    let memory_md = input.memory_md.unwrap_or_default();

    memory.write_bot_memory(&bot.slug, &soul_md, &memory_md).await?;

    Ok(Redirect::to(format!("/?bot={}&tab=memory", bot.slug))
        .with("status", format!("Saved {} memory files.", bot.name)))
}
