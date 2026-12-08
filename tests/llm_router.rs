use app::agent::llm::{
    ChatMessage, CompletionRequest, LlmError, LlmRouter, parse_anthropic_sse_data, parse_gemini_sse_data,
    parse_openai_sse_data,
};
use app::agent::pricing::compute_cost_usd_micros;
use app::models::{MessageRole, ProviderKind};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn spawn_mock_http_server(
    status_line: &'static str,
    content_type: &'static str,
    body: &'static str,
) -> (String, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");

    let handle = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let mut buf = vec![0u8; 8192];
        let n = socket.read(&mut buf).await.unwrap_or(0);
        let raw_req = String::from_utf8_lossy(&buf[..n]).to_string();

        let response = format!(
            "HTTP/1.1 {status_line}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = socket.write_all(response.as_bytes()).await;
        let _ = socket.shutdown().await;
        raw_req
    });

    (format!("http://{addr}"), handle)
}

#[test]
fn pricing_prefers_reported_cost_and_estimates_models() {
    assert_eq!(
        compute_cost_usd_micros("anthropic/claude-sonnet-4", 1000, 0, 500, Some(0.012345)),
        12_345
    );

    let sonnet_micros = compute_cost_usd_micros("anthropic/claude-sonnet-4", 1_000_000, 500_000, 100_000, None);
    assert_eq!(sonnet_micros, 3_150_000);

    let flash_micros = compute_cost_usd_micros("google/gemini-2.5-flash", 1_000_000, 0, 1_000_000, None);
    assert_eq!(flash_micros, 750_000);
}

#[test]
fn sse_parsers_extract_deltas_usage_and_errors() {
    let openai_chunk = parse_openai_sse_data(
        r#"{"choices":[{"delta":{"content":"Hello"}}],"usage":{"prompt_tokens":120,"prompt_tokens_details":{"cached_tokens":40},"completion_tokens":15,"cost":0.0025}}"#,
    );
    assert_eq!(openai_chunk.text.as_deref(), Some("Hello"));
    assert_eq!(openai_chunk.usage.as_ref().map(|u| u.cached_tokens), Some(40));
    assert_eq!(
        openai_chunk.usage.as_ref().and_then(|u| u.reported_cost_usd),
        Some(0.0025)
    );
    assert!(parse_openai_sse_data("[DONE]").done);

    let anthropic_start = parse_anthropic_sse_data(
        r#"{"type":"message_start","message":{"usage":{"input_tokens":50,"cache_read_input_tokens":200}}}"#,
    );
    assert_eq!(anthropic_start.usage.as_ref().map(|u| u.input_tokens), Some(250));
    assert_eq!(anthropic_start.usage.as_ref().map(|u| u.cached_tokens), Some(200));

    let anthropic_delta =
        parse_anthropic_sse_data(r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"World"}}"#);
    assert_eq!(anthropic_delta.text.as_deref(), Some("World"));

    let gemini_chunk = parse_gemini_sse_data(
        r#"{"candidates":[{"content":{"parts":[{"text":"Hi from Gemini"}]}}],"usageMetadata":{"promptTokenCount":80,"cachedContentTokenCount":20,"candidatesTokenCount":12}}"#,
    );
    assert_eq!(gemini_chunk.text.as_deref(), Some("Hi from Gemini"));
    assert_eq!(gemini_chunk.usage.as_ref().map(|u| u.output_tokens), Some(12));
}

#[tokio::test]
async fn router_streams_openai_anthropic_and_gemini_over_http() {
    let router = LlmRouter::new();

    let openai_sse = "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n\
        data: {\"choices\":[{\"delta\":{\"content\":\"lo!\"}}]}\n\n\
        data: {\"choices\":[],\"usage\":{\"prompt_tokens\":100,\"completion_tokens\":20,\"cost\":0.001}}\n\n\
        data: [DONE]\n\n";
    let (base_url, req_task) = spawn_mock_http_server("200 OK", "text/event-stream", openai_sse).await;

    let mut deltas = Vec::new();
    let result = router
        .stream_completion(
            &CompletionRequest {
                provider: ProviderKind::Openrouter,
                api_key: "sk-or-demo".into(),
                base_url: Some(base_url),
                model: "anthropic/claude-sonnet-4".into(),
                system_prompt: "Be concise".into(),
                messages: vec![ChatMessage {
                    role: MessageRole::User,
                    content: "Hi".into(),
                }],
                max_tokens: 256,
            },
            |delta| deltas.push(delta.to_owned()),
        )
        .await
        .expect("openrouter stream succeeds");

    assert_eq!(result.content, "Hello!");
    assert_eq!(deltas, vec!["Hel", "lo!"]);
    assert_eq!(result.input_tokens, 100);
    assert_eq!(result.output_tokens, 20);
    assert_eq!(result.cost_usd_micros, 1000);
    let raw_req = req_task.await.expect("raw req");
    assert!(raw_req.contains("POST /chat/completions"));
    assert!(
        raw_req.contains("authorization: Bearer sk-or-demo") || raw_req.contains("Authorization: Bearer sk-or-demo")
    );

    let anthropic_sse = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":30,\"cache_read_input_tokens\":70}}}\n\n\
        event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"Anthropic ok\"}}\n\n\
        event: message_delta\ndata: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":10}}\n\n\
        event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n";
    let (anth_url, anth_task) = spawn_mock_http_server("200 OK", "text/event-stream", anthropic_sse).await;

    let anth_res = router
        .stream_completion(
            &CompletionRequest {
                provider: ProviderKind::Anthropic,
                api_key: "sk-ant-demo".into(),
                base_url: Some(anth_url),
                model: "claude-sonnet-4".into(),
                system_prompt: "System".into(),
                messages: vec![ChatMessage {
                    role: MessageRole::User,
                    content: "Ping".into(),
                }],
                max_tokens: 256,
            },
            |_| {},
        )
        .await
        .expect("anthropic stream succeeds");

    assert_eq!(anth_res.content, "Anthropic ok");
    assert_eq!(anth_res.input_tokens, 100);
    assert_eq!(anth_res.cached_tokens, 70);
    assert_eq!(anth_res.output_tokens, 10);
    let anth_raw = anth_task.await.expect("anth req");
    assert!(anth_raw.contains("POST /v1/messages"));
    assert!(anth_raw.to_ascii_lowercase().contains("x-api-key: sk-ant-demo"));

    let gemini_sse = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Gemini ok\"}]}}],\"usageMetadata\":{\"promptTokenCount\":40,\"cachedContentTokenCount\":10,\"candidatesTokenCount\":8}}\n\n";
    let (gem_url, gem_task) = spawn_mock_http_server("200 OK", "text/event-stream", gemini_sse).await;

    let gem_res = router
        .stream_completion(
            &CompletionRequest {
                provider: ProviderKind::Google,
                api_key: "gem-demo".into(),
                base_url: Some(gem_url),
                model: "gemini-2.5-flash".into(),
                system_prompt: "System".into(),
                messages: vec![ChatMessage {
                    role: MessageRole::User,
                    content: "Ping".into(),
                }],
                max_tokens: 256,
            },
            |_| {},
        )
        .await
        .expect("gemini stream succeeds");

    assert_eq!(gem_res.content, "Gemini ok");
    assert_eq!(gem_res.input_tokens, 40);
    assert_eq!(gem_res.cached_tokens, 10);
    assert_eq!(gem_res.output_tokens, 8);
    let gem_raw = gem_task.await.expect("gem req");
    assert!(gem_raw.contains("streamGenerateContent?alt=sse"));

    let (err_url, _) = spawn_mock_http_server("401 Unauthorized", "application/json", r#"{"error":"bad key"}"#).await;
    let err = router
        .stream_completion(
            &CompletionRequest {
                provider: ProviderKind::Openai,
                api_key: "bad".into(),
                base_url: Some(err_url),
                model: "gpt-5".into(),
                system_prompt: "System".into(),
                messages: vec![ChatMessage {
                    role: MessageRole::User,
                    content: "Ping".into(),
                }],
                max_tokens: 64,
            },
            |_| {},
        )
        .await
        .expect_err("401 should error");

    assert!(matches!(err, LlmError::ProviderStatus { status: 401, .. }));
}
