use std::collections::BTreeMap;
use std::time::Duration;

use ct_codecs::{Base64UrlSafeNoPadding, Encoder};
use laravel::cache;
use laravel::crypt;
use laravel::model::update;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use url::Url;

use crate::models::{McpInstance, McpTransport};

pub const OAUTH_CLIENT_ID: &str = "__oauth_client_id";
pub const OAUTH_CLIENT_SECRET: &str = "__oauth_client_secret";
pub const OAUTH_TOKEN_ENDPOINT: &str = "__oauth_token_endpoint";
pub const OAUTH_ISSUER: &str = "__oauth_issuer";
pub const OAUTH_RESOURCE: &str = "__oauth_resource";
pub const OAUTH_REFRESH_TOKEN: &str = "__oauth_refresh_token";
pub const OAUTH_EXPIRES_AT: &str = "__oauth_expires_at";
pub const OAUTH_REDIRECT_URI: &str = "__oauth_redirect_uri";
pub const OAUTH_WORKSPACE_NAME: &str = "__oauth_workspace_name";

const USER_AGENT: &str = "Pulse-MCP-Client/1.0";

#[derive(Debug, Error)]
pub enum McpOAuthError {
    #[error("OAuth is only supported for Streamable HTTP MCP instances")]
    UnsupportedTransport,
    #[error("invalid MCP server URL: {0}")]
    InvalidUrl(String),
    #[error("OAuth discovery failed: {0}")]
    Discovery(String),
    #[error("dynamic client registration failed: {0}")]
    Registration(String),
    #[error("invalid or expired OAuth state")]
    InvalidState,
    #[error("OAuth issuer mismatch")]
    IssuerMismatch,
    #[error("OAuth token exchange failed: {0}")]
    TokenExchange(String),
    #[error("internal OAuth error: {0}")]
    Internal(String),
}

#[derive(Clone, Debug, Serialize)]
pub struct McpOAuthStatus {
    pub connected: bool,
    pub workspace_name: Option<String>,
    pub expires_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct ProtectedResourceMetadata {
    resource: Option<String>,
    authorization_servers: Option<Vec<String>>,
    scopes_supported: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct AuthorizationServerMetadata {
    issuer: Option<String>,
    authorization_endpoint: Option<String>,
    token_endpoint: Option<String>,
    registration_endpoint: Option<String>,
    scopes_supported: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct DynamicClientResponse {
    client_id: String,
    client_secret: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: Option<i64>,
    refresh_token: Option<String>,
    workspace_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PendingOAuthFlow {
    mcp_instance_id: i64,
    code_verifier: String,
    client_id: String,
    client_secret: Option<String>,
    token_endpoint: String,
    issuer: String,
    resource: String,
    redirect_uri: String,
}

pub fn oauth_status(instance: &McpInstance) -> McpOAuthStatus {
    let connected = instance.secrets_json.contains_key(OAUTH_TOKEN_ENDPOINT)
        && instance
            .secrets_json
            .get("Authorization")
            .is_some_and(|value| !value.trim().is_empty());

    let workspace_name = instance
        .secrets_json
        .get(OAUTH_WORKSPACE_NAME)
        .filter(|value| !value.trim().is_empty())
        .cloned();

    let expires_at = instance
        .secrets_json
        .get(OAUTH_EXPIRES_AT)
        .and_then(|value| value.parse::<i64>().ok());

    McpOAuthStatus {
        connected,
        workspace_name,
        expires_at,
    }
}

pub fn is_internal_secret_key(key: &str) -> bool {
    key.starts_with("__")
}

pub async fn start_oauth_flow(
    instance: &McpInstance,
    redirect_uri: &str,
    client_uri: &str,
) -> Result<String, McpOAuthError> {
    if instance.transport != McpTransport::StreamableHttp {
        return Err(McpOAuthError::UnsupportedTransport);
    }

    let client = http_client()?;
    let mcp_url =
        Url::parse(instance.command_or_url.trim()).map_err(|err| McpOAuthError::InvalidUrl(err.to_string()))?;

    let (resource, auth_server_url, resource_scopes) = discover_protected_resource(&client, &mcp_url).await?;
    let auth_meta = discover_authorization_server(&client, &auth_server_url).await?;

    let authorization_endpoint = auth_meta
        .authorization_endpoint
        .ok_or_else(|| McpOAuthError::Discovery("missing authorization_endpoint".to_owned()))?;
    let token_endpoint = auth_meta
        .token_endpoint
        .ok_or_else(|| McpOAuthError::Discovery("missing token_endpoint".to_owned()))?;
    let issuer = auth_meta.issuer.unwrap_or_else(|| auth_server_url.clone());

    let (client_id, client_secret) = resolve_or_register_client(
        &client,
        instance,
        &issuer,
        redirect_uri,
        client_uri,
        auth_meta.registration_endpoint.as_deref(),
    )
    .await?;

    let state = random_base64url(32)?;
    let code_verifier = random_base64url(32)?;
    let code_challenge = pkce_s256_challenge(&code_verifier)?;

    let pending = PendingOAuthFlow {
        mcp_instance_id: instance.id,
        code_verifier,
        client_id: client_id.clone(),
        client_secret,
        token_endpoint,
        issuer,
        resource: resource.clone(),
        redirect_uri: redirect_uri.to_owned(),
    };

    let serialized = serde_json::to_string(&pending).map_err(|err| McpOAuthError::Internal(err.to_string()))?;
    let encrypted = crypt::encrypt_string(&serialized).map_err(|err| McpOAuthError::Internal(err.to_string()))?;
    cache::put(&pending_cache_key(&state), encrypted, 10.minutes())
        .await
        .map_err(|err| McpOAuthError::Internal(err.to_string()))?;

    let mut auth_url = Url::parse(&authorization_endpoint)
        .map_err(|err| McpOAuthError::Discovery(format!("invalid authorization_endpoint: {err}")))?;

    let scopes = if !resource_scopes.is_empty() {
        resource_scopes
    } else {
        auth_meta.scopes_supported.unwrap_or_default()
    };
    let scope_value = select_scope(&scopes);

    {
        let mut pairs = auth_url.query_pairs_mut();
        pairs.append_pair("response_type", "code");
        pairs.append_pair("resource", &resource);
        pairs.append_pair("client_id", &client_id);
        pairs.append_pair("redirect_uri", redirect_uri);
        pairs.append_pair("state", &state);
        pairs.append_pair("code_challenge", &code_challenge);
        pairs.append_pair("code_challenge_method", "S256");
        pairs.append_pair("prompt", "consent");
        if let Some(scope) = scope_value {
            pairs.append_pair("scope", &scope);
        }
    }

    Ok(auth_url.to_string())
}

pub async fn complete_oauth_callback(code: &str, state: &str, iss: Option<&str>) -> Result<McpInstance, McpOAuthError> {
    let encrypted: String = cache::pull(&pending_cache_key(state))
        .await
        .map_err(|err| McpOAuthError::Internal(err.to_string()))?
        .ok_or(McpOAuthError::InvalidState)?;

    let decrypted = crypt::decrypt_string(&encrypted).map_err(|_| McpOAuthError::InvalidState)?;
    let pending: PendingOAuthFlow = serde_json::from_str(&decrypted).map_err(|_| McpOAuthError::InvalidState)?;

    if let Some(returned_iss) = iss
        && returned_iss.trim_end_matches('/') != pending.issuer.trim_end_matches('/')
    {
        return Err(McpOAuthError::IssuerMismatch);
    }

    let client = http_client()?;
    let mut form = vec![
        ("grant_type", "authorization_code".to_owned()),
        ("resource", pending.resource.clone()),
        ("code", code.to_owned()),
        ("client_id", pending.client_id.clone()),
        ("redirect_uri", pending.redirect_uri.clone()),
        ("code_verifier", pending.code_verifier.clone()),
    ];
    if let Some(secret) = &pending.client_secret {
        form.push(("client_secret", secret.clone()));
    }

    let encoded_form = encode_form(&form);
    let response = client
        .post(&pending.token_endpoint)
        .header("Accept", "application/json")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("User-Agent", USER_AGENT)
        .body(encoded_form)
        .send()
        .await
        .map_err(|err| McpOAuthError::TokenExchange(err.to_string()))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|err| McpOAuthError::TokenExchange(err.to_string()))?;
    if !status.is_success() {
        return Err(McpOAuthError::TokenExchange(format!("HTTP {status}: {body}")));
    }

    let tokens: TokenResponse =
        serde_json::from_str(&body).map_err(|err| McpOAuthError::TokenExchange(err.to_string()))?;

    let mut instance = McpInstance::find_or_fail(pending.mcp_instance_id)
        .await
        .map_err(|err| McpOAuthError::Internal(err.to_string()))?;

    let mut secrets: BTreeMap<String, String> = (*instance.secrets_json).clone();
    secrets.insert("Authorization".to_owned(), format!("Bearer {}", tokens.access_token));
    secrets.insert(OAUTH_CLIENT_ID.to_owned(), pending.client_id);
    if let Some(secret) = pending.client_secret {
        secrets.insert(OAUTH_CLIENT_SECRET.to_owned(), secret);
    } else {
        secrets.remove(OAUTH_CLIENT_SECRET);
    }
    secrets.insert(OAUTH_TOKEN_ENDPOINT.to_owned(), pending.token_endpoint);
    secrets.insert(OAUTH_ISSUER.to_owned(), pending.issuer);
    secrets.insert(OAUTH_RESOURCE.to_owned(), pending.resource);
    secrets.insert(OAUTH_REDIRECT_URI.to_owned(), pending.redirect_uri);
    if let Some(refresh_token) = tokens.refresh_token {
        secrets.insert(OAUTH_REFRESH_TOKEN.to_owned(), refresh_token);
    }
    if let Some(expires_in) = tokens.expires_in {
        let expires_at = laravel::now().timestamp().as_second() + expires_in;
        secrets.insert(OAUTH_EXPIRES_AT.to_owned(), expires_at.to_string());
    }
    if let Some(workspace_name) = tokens.workspace_name
        && !workspace_name.trim().is_empty()
    {
        secrets.insert(OAUTH_WORKSPACE_NAME.to_owned(), workspace_name);
    }

    update!(instance { secrets_json: secrets })
        .await
        .map_err(|err| McpOAuthError::Internal(err.to_string()))?;

    Ok(instance)
}

pub async fn ensure_fresh_access_token(instance: &McpInstance) -> Result<McpInstance, McpOAuthError> {
    let Some(refresh_token) = instance.secrets_json.get(OAUTH_REFRESH_TOKEN) else {
        return Ok(instance.clone());
    };
    let Some(token_endpoint) = instance.secrets_json.get(OAUTH_TOKEN_ENDPOINT) else {
        return Ok(instance.clone());
    };
    let Some(client_id) = instance.secrets_json.get(OAUTH_CLIENT_ID) else {
        return Ok(instance.clone());
    };

    let now_secs = laravel::now().timestamp().as_second();
    if let Some(expires_at) = instance
        .secrets_json
        .get(OAUTH_EXPIRES_AT)
        .and_then(|value| value.parse::<i64>().ok())
        && now_secs + 120 < expires_at
    {
        return Ok(instance.clone());
    }

    let client = http_client()?;
    let mut form = vec![
        ("grant_type", "refresh_token".to_owned()),
        ("refresh_token", refresh_token.clone()),
        ("client_id", client_id.clone()),
    ];
    if let Some(resource) = instance.secrets_json.get(OAUTH_RESOURCE) {
        form.push(("resource", resource.clone()));
    }
    if let Some(secret) = instance.secrets_json.get(OAUTH_CLIENT_SECRET) {
        form.push(("client_secret", secret.clone()));
    }

    let encoded_form = encode_form(&form);
    let response = client
        .post(token_endpoint)
        .header("Accept", "application/json")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("User-Agent", USER_AGENT)
        .body(encoded_form)
        .send()
        .await
        .map_err(|err| McpOAuthError::TokenExchange(err.to_string()))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|err| McpOAuthError::TokenExchange(err.to_string()))?;
    if !status.is_success() {
        return Err(McpOAuthError::TokenExchange(format!("HTTP {status}: {body}")));
    }

    let tokens: TokenResponse =
        serde_json::from_str(&body).map_err(|err| McpOAuthError::TokenExchange(err.to_string()))?;

    let mut fresh = McpInstance::find_or_fail(instance.id)
        .await
        .map_err(|err| McpOAuthError::Internal(err.to_string()))?;
    let mut secrets: BTreeMap<String, String> = (*fresh.secrets_json).clone();
    secrets.insert("Authorization".to_owned(), format!("Bearer {}", tokens.access_token));
    if let Some(next_refresh) = tokens.refresh_token {
        secrets.insert(OAUTH_REFRESH_TOKEN.to_owned(), next_refresh);
    }
    if let Some(expires_in) = tokens.expires_in {
        let expires_at = laravel::now().timestamp().as_second() + expires_in;
        secrets.insert(OAUTH_EXPIRES_AT.to_owned(), expires_at.to_string());
    }

    update!(fresh { secrets_json: secrets })
        .await
        .map_err(|err| McpOAuthError::Internal(err.to_string()))?;

    Ok(fresh)
}

async fn discover_protected_resource(
    client: &reqwest::Client,
    mcp_url: &Url,
) -> Result<(String, String, Vec<String>), McpOAuthError> {
    let origin = mcp_url.origin().ascii_serialization();
    let mut candidates = Vec::new();

    if let Ok(probe) = client
        .post(mcp_url.as_str())
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .header("User-Agent", USER_AGENT)
        .body(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#)
        .send()
        .await
        && let Some(www_auth) = probe
            .headers()
            .get("www-authenticate")
            .and_then(|value| value.to_str().ok())
        && let Some(meta_url) = extract_header_param(www_auth, "resource_metadata")
    {
        candidates.push(meta_url);
    }

    let path = mcp_url.path().trim_end_matches('/');
    if !path.is_empty() && path != "/" {
        candidates.push(format!("{origin}/.well-known/oauth-protected-resource{path}"));
    }
    candidates.push(format!("{origin}/.well-known/oauth-protected-resource"));

    for url in candidates {
        let Ok(resp) = client.get(&url).header("User-Agent", USER_AGENT).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        if let Ok(meta) = resp.json::<ProtectedResourceMetadata>().await {
            let resource = meta.resource.unwrap_or_else(|| mcp_url.to_string());
            let auth_server = meta
                .authorization_servers
                .and_then(|mut list| if list.is_empty() { None } else { Some(list.remove(0)) })
                .unwrap_or_else(|| origin.clone());
            let scopes = meta.scopes_supported.unwrap_or_default();
            return Ok((resource, auth_server, scopes));
        }
    }

    Ok((mcp_url.to_string(), origin, Vec::new()))
}

async fn discover_authorization_server(
    client: &reqwest::Client,
    auth_server_url: &str,
) -> Result<AuthorizationServerMetadata, McpOAuthError> {
    let trimmed = auth_server_url.trim_end_matches('/');
    let candidates = [
        format!("{trimmed}/.well-known/oauth-authorization-server"),
        format!("{trimmed}/.well-known/openid-configuration"),
    ];

    for url in candidates {
        let Ok(resp) = client.get(&url).header("User-Agent", USER_AGENT).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        if let Ok(meta) = resp.json::<AuthorizationServerMetadata>().await {
            return Ok(meta);
        }
    }

    Err(McpOAuthError::Discovery(format!(
        "no OAuth authorization server metadata found at {trimmed}"
    )))
}

async fn resolve_or_register_client(
    client: &reqwest::Client,
    instance: &McpInstance,
    issuer: &str,
    redirect_uri: &str,
    client_uri: &str,
    registration_endpoint: Option<&str>,
) -> Result<(String, Option<String>), McpOAuthError> {
    if let Some(existing_id) = instance.secrets_json.get(OAUTH_CLIENT_ID)
        && instance.secrets_json.get(OAUTH_ISSUER).map(String::as_str) == Some(issuer)
        && instance.secrets_json.get(OAUTH_REDIRECT_URI).map(String::as_str) == Some(redirect_uri)
    {
        return Ok((
            existing_id.clone(),
            instance.secrets_json.get(OAUTH_CLIENT_SECRET).cloned(),
        ));
    }

    let endpoint = registration_endpoint
        .ok_or_else(|| McpOAuthError::Registration("server does not advertise registration_endpoint".to_owned()))?;

    let payload = serde_json::json!({
        "client_name": "Pulse",
        "client_uri": client_uri,
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });

    let response = client
        .post(endpoint)
        .header("Accept", "application/json")
        .header("User-Agent", USER_AGENT)
        .json(&payload)
        .send()
        .await
        .map_err(|err| McpOAuthError::Registration(err.to_string()))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|err| McpOAuthError::Registration(err.to_string()))?;
    if !status.is_success() {
        return Err(McpOAuthError::Registration(format!("HTTP {status}: {body}")));
    }

    let reg: DynamicClientResponse =
        serde_json::from_str(&body).map_err(|err| McpOAuthError::Registration(err.to_string()))?;
    Ok((reg.client_id, reg.client_secret))
}

fn select_scope(scopes: &[String]) -> Option<String> {
    if scopes.iter().any(|item| item == "default") {
        return Some("default".to_owned());
    }
    if scopes.is_empty() {
        return None;
    }
    Some(scopes.join(" "))
}

fn extract_header_param(header: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=\"");
    let start = header.find(&needle)? + needle.len();
    let rest = &header[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

fn pending_cache_key(state: &str) -> String {
    format!("pulse:mcp_oauth:{state}")
}

fn random_base64url(len: usize) -> Result<String, McpOAuthError> {
    let mut bytes = vec![0u8; len];
    getrandom::fill(&mut bytes).map_err(|err| McpOAuthError::Internal(err.to_string()))?;
    Base64UrlSafeNoPadding::encode_to_string(bytes).map_err(|err| McpOAuthError::Internal(err.to_string()))
}

pub fn pkce_s256_challenge(verifier: &str) -> Result<String, McpOAuthError> {
    let digest = Sha256::digest(verifier.as_bytes());
    Base64UrlSafeNoPadding::encode_to_string(digest).map_err(|err| McpOAuthError::Internal(err.to_string()))
}

fn encode_form(pairs: &[(&str, String)]) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        serializer.append_pair(k, v);
    }
    serializer.finish()
}

fn http_client() -> Result<reqwest::Client, McpOAuthError> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|err| McpOAuthError::Internal(err.to_string()))
}
