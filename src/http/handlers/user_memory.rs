use laravel::container::Inject;
use laravel::prelude::*;

use crate::agent::memory::MemoryStore;

#[laravel::input]
#[validate(anyone)]
pub struct UpdateUserMemory {
    #[validate(max_length(64000))]
    pub content: Option<String>,
}

pub async fn update(memory: Inject<MemoryStore>, Valid(input): Valid<UpdateUserMemory>) -> laravel::Result<Redirect> {
    let content = input.content.unwrap_or_default();
    memory.write_user_md(&content).await?;

    Ok(Redirect::to("/?tab=memory").with("status", "Saved USER.md."))
}
