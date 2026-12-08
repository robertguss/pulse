use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use app::agent::mcp_oauth::{
    OAUTH_EXPIRES_AT, OAUTH_REFRESH_TOKEN, ensure_fresh_access_token, oauth_status, pkce_s256_challenge,
};
use app::models::{McpInstance, McpTransport};
use laravel::model::create;
use laravel::testing::prelude::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

async fn spawn_mock_oauth_mcp_server() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let base = format!("http://{addr}");
    let token_bodies = Arc::new(Mutex::new(Vec::new()));
    let bodies_clone = Arc::clone(&token_bodies);
    let base_clone = base.clone();

    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            let mut header_end = None;
            let mut content_length = 0usize;

            while let Ok(n) = socket.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
                if header_end.is_none()
                    && let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                {
                    header_end = Some(pos + 4);
                    let header_text = String::from_utf8_lossy(&raw[..pos]);
                    for line in header_text.lines() {
                        if let Some((k, v)) = line.split_once(':')
                            && k.trim().eq_ignore_ascii_case("content-length")
                        {
                            content_length = v.trim().parse().unwrap_or(0);
                        }
                    }
                }
                if let Some(end) = header_end
                    && raw.len() >= end + content_length
                {
                    break;
                }
            }

            let Some(end) = header_end else {
                continue;
            };
            let header_text = String::from_utf8_lossy(&raw[..end]);
            let first_line = header_text.lines().next().unwrap_or("");
            let path = first_line.split_whitespace().nth(1).unwrap_or("/");
            let body_text = String::from_utf8_lossy(&raw[end..]).into_owned();

            let (status, extra_headers, resp_body) = match path {
                "/mcp" => (
                    "401 Unauthorized",
                    format!(
                        "WWW-Authenticate: Bearer realm=\"OAuth\", resource_metadata=\"{base_clone}/.well-known/oauth-protected-resource/mcp\"\r\n"
                    ),
                    String::new(),
                ),
                "/.well-known/oauth-protected-resource/mcp" => (
                    "200 OK",
                    "Content-Type: application/json\r\n".to_owned(),
                    serde_json::json!({
                        "resource": format!("{base_clone}/mcp"),
                        "authorization_servers": [base_clone],
                        "scopes_supported": ["default"],
                    })
                    .to_string(),
                ),
                "/.well-known/oauth-authorization-server" => (
                    "200 OK",
                    "Content-Type: application/json\r\n".to_owned(),
                    serde_json::json!({
                        "issuer": base_clone,
                        "authorization_endpoint": format!("{base_clone}/authorize"),
                        "token_endpoint": format!("{base_clone}/token"),
                        "registration_endpoint": format!("{base_clone}/register"),
                        "code_challenge_methods_supported": ["S256"],
                    })
                    .to_string(),
                ),
                "/register" => (
                    "201 Created",
                    "Content-Type: application/json\r\n".to_owned(),
                    serde_json::json!({
                        "client_id": "dcr_client_123",
                    })
                    .to_string(),
                ),
                "/token" => {
                    bodies_clone.lock().expect("lock").push(body_text.clone());
                    let is_refresh = body_text.contains("grant_type=refresh_token");
                    let payload = if is_refresh {
                        serde_json::json!({
                            "access_token": "fresh_tok_2",
                            "token_type": "bearer",
                            "expires_in": 3600,
                            "refresh_token": "refresh_tok_2",
                        })
                    } else {
                        serde_json::json!({
                            "access_token": "initial_tok_1",
                            "token_type": "bearer",
                            "expires_in": 60,
                            "refresh_token": "refresh_tok_1",
                            "workspace_name": "Acme Work",
                        })
                    };
                    (
                        "200 OK",
                        "Content-Type: application/json\r\n".to_owned(),
                        payload.to_string(),
                    )
                }
                _ => ("404 Not Found", String::new(), String::new()),
            };

            let resp = format!(
                "HTTP/1.1 {status}\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                resp_body.len()
            );
            let _ = socket.write_all(resp.as_bytes()).await;
            let _ = socket.shutdown().await;
        }
    });

    (base, token_bodies)
}

#[laravel::test]
async fn mcp_oauth_flow_discovers_registers_exchanges_pkce_and_refreshes_tokens(
    app: Application,
) -> laravel::Result<()> {
    let (base, token_bodies) = spawn_mock_oauth_mcp_server().await;

    let instance = create!(McpInstance {
        name: "notion-work",
        label: "Work Notion",
        transport: McpTransport::StreamableHttp,
        command_or_url: format!("{base}/mcp"),
        args_json: "[]",
        secrets_json: BTreeMap::<String, String>::new(),
        enabled: true,
    })
    .await?;

    let start_res = app.get(format!("/mcp-instances/{}/oauth/start", instance.id)).await;
    start_res.assert_redirect();
    let location = start_res.header("location").expect("redirect location");
    let auth_url = Url::parse(location).expect("valid auth url");
    assert_eq!(auth_url.path(), "/authorize");

    let params: BTreeMap<String, String> = auth_url.query_pairs().into_owned().collect();
    assert_eq!(params.get("response_type").map(String::as_str), Some("code"));
    assert_eq!(params.get("client_id").map(String::as_str), Some("dcr_client_123"));
    assert_eq!(params.get("code_challenge_method").map(String::as_str), Some("S256"));
    assert_eq!(
        params.get("resource").map(String::as_str),
        Some(format!("{base}/mcp").as_str())
    );
    let state = params.get("state").expect("state param").clone();
    let challenge = params.get("code_challenge").expect("challenge param").clone();

    let cb_url = format!(
        "/mcp-instances/oauth/callback?code=auth_code_99&state={state}&iss={}",
        url::form_urlencoded::byte_serialize(base.as_bytes()).collect::<String>()
    );
    app.get(cb_url).await.assert_redirect_to("/?tab=tools");

    let connected = McpInstance::find_or_fail(instance.id).await?;
    assert_eq!(
        connected.secrets_json.get("Authorization").map(String::as_str),
        Some("Bearer initial_tok_1")
    );
    assert_eq!(
        connected.secrets_json.get(OAUTH_REFRESH_TOKEN).map(String::as_str),
        Some("refresh_tok_1")
    );
    assert!(connected.secrets_json.contains_key(OAUTH_EXPIRES_AT));

    let status = oauth_status(&connected);
    assert!(status.connected);
    assert_eq!(status.workspace_name.as_deref(), Some("Acme Work"));

    let first_body = token_bodies.lock().expect("lock")[0].clone();
    let form_map: BTreeMap<String, String> = url::form_urlencoded::parse(first_body.as_bytes())
        .into_owned()
        .collect();
    let verifier = form_map.get("code_verifier").expect("code_verifier sent");
    assert_eq!(pkce_s256_challenge(verifier).expect("challenge"), challenge);

    let refreshed = ensure_fresh_access_token(&connected).await.expect("auto-refreshed");
    assert_eq!(
        refreshed.secrets_json.get("Authorization").map(String::as_str),
        Some("Bearer fresh_tok_2")
    );
    assert_eq!(
        refreshed.secrets_json.get(OAUTH_REFRESH_TOKEN).map(String::as_str),
        Some("refresh_tok_2")
    );

    Ok(())
}
