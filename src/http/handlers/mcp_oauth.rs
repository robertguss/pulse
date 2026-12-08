use laravel::prelude::*;

use crate::agent::mcp_oauth::{complete_oauth_callback, start_oauth_flow};
use crate::models::McpInstance;

#[laravel::query]
pub struct OAuthCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub iss: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

pub async fn start(mcp_instance: McpInstance) -> laravel::Result<Redirect> {
    let base_url = laravel::config().app.url.trim_end_matches('/').to_owned();
    let redirect_uri = format!("{base_url}/mcp-instances/oauth/callback");

    match start_oauth_flow(&mcp_instance, &redirect_uri, &base_url).await {
        Ok(auth_url) => Ok(Redirect::to(auth_url)),
        Err(error) => Ok(Redirect::to("/?tab=tools").with(
            "status",
            format!("Could not start OAuth for '{}': {error}", mcp_instance.name),
        )),
    }
}

pub async fn callback(Query(query): Query<OAuthCallbackQuery>) -> laravel::Result<Redirect> {
    if let Some(error) = query.error {
        let detail = query
            .error_description
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(error);
        return Ok(Redirect::to("/?tab=tools").with("status", format!("OAuth authorization failed: {detail}")));
    }

    let (Some(code), Some(state)) = (query.code.as_deref(), query.state.as_deref()) else {
        return Ok(Redirect::to("/?tab=tools").with("status", "OAuth callback missing code or state."));
    };

    match complete_oauth_callback(code, state, query.iss.as_deref()).await {
        Ok(instance) => Ok(Redirect::to("/?tab=tools").with(
            "status",
            format!("Connected OAuth for '{}'. Click Discover to load tools.", instance.name),
        )),
        Err(error) => Ok(Redirect::to("/?tab=tools").with("status", format!("OAuth connection failed: {error}"))),
    }
}
