use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{ProviderKey, ProviderKind};

#[laravel::input]
#[validate(anyone)]
pub struct StoreProviderKey {
    pub provider: ProviderKind,
    #[validate(required, max_length(120))]
    pub label: String,
    #[validate(max_length(500))]
    pub base_url: Option<String>,
    #[validate(required, max_length(2000))]
    pub api_key: String,
}

pub async fn store(Valid(input): Valid<StoreProviderKey>) -> laravel::Result<Redirect> {
    if input.provider == ProviderKind::Custom && input.base_url.as_deref().map(str::trim).unwrap_or("").is_empty() {
        invalid!(base_url => "Custom providers require a base URL.");
    }

    let key = create!(ProviderKey {
        provider: input.provider,
        label: input.label,
        base_url: input.base_url,
        api_key: input.api_key,
        enabled: true,
    })
    .await?;

    Ok(Redirect::to("/?tab=settings").with("status", format!("Saved encrypted {} key.", key.label)))
}

pub async fn destroy(provider_key: ProviderKey) -> laravel::Result<Redirect> {
    provider_key.delete().await?;

    Ok(Redirect::to("/?tab=settings").with("status", "Provider key deleted."))
}
