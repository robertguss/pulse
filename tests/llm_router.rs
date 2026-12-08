use app::agent::llm::{
    ChatMessage, CompletionRequest, LlmError, LlmRouter, parse_anthropic_sse_data, parse_gemini_sse_data,
    parse_openai_sse_data,
};
use app::agent::pricing::compute_cost_usd_micros;
use app::agent::tools::ToolDefinition;
use app::models::{MessageRole, ProviderKind};
use serde_json::json;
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
        let mut buf = vec![0u8; 16384];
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
fn sse_parsers_extract_deltas_tools_usage_and_errors() {
    let openai_chunk = parse_openai_sse_data(
        r#"{"choices":[{"delta":{"content":"Hello","tool_calls":[{"index":0,"id":"call_1","function":{"name":"memory_read","arguments":"{}"}}]}}],"usage":{"prompt_tokens":120,"prompt_tokens_details":{"cached_tokens":40},"completion_tokens":15,"cost":0.0025}}"#,
    );
    assert_eq!(openai_chunk.text.as_deref(), Some("Hello"));
    assert_eq!(openai_chunk.tool_deltas.len(), 1);
    assert_eq!(openai_chunk.tool_deltas[0].name.as_deref(), Some("memory_read"));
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

    let anthropic_tool_start = parse_anthropic_sse_data(
        r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_1","name":"workspace_read"}}"#,
    );
    assert_eq!(anthropic_tool_start.tool_deltas.len(), 1);
    assert_eq!(
        anthropic_tool_start.tool_deltas[0].name.as_deref(),
        Some("workspace_read")
    );

    let anthropic_tool_delta = parse_anthropic_sse_data(
        r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path\":\"a.txt\"}"}}"#,
    );
    assert_eq!(
        anthropic_tool_delta.tool_deltas[0].arguments_delta.as_deref(),
        Some("{\"path\":\"a.txt\"}")
    );

    let gemini_chunk = parse_gemini_sse_data(
        r#"{"candidates":[{"content":{"parts":[{"text":"Hi"},{"functionCall":{"name":"memory_read","args":{}}}]}}],"usageMetadata":{"promptTokenCount":80,"cachedContentTokenCount":20,"candidatesTokenCount":12}}"#,
    );
    assert_eq!(gemini_chunk.text.as_deref(), Some("Hi"));
    assert_eq!(gemini_chunk.tool_deltas.len(), 1);
    assert_eq!(gemini_chunk.tool_deltas[0].name.as_deref(), Some("memory_read"));
    assert_eq!(gemini_chunk.usage.as_ref().map(|u| u.output_tokens), Some(12));
}

#[tokio::test]
async fn router_streams_text_and_tool_calls_across_providers() {
    let router = LlmRouter::new();
    let sample_tools = vec![ToolDefinition {
        name: "workspace_write".into(),
        description: "Write a file".into(),
        input_schema: json!({"type":"object","properties":{"path":{"type":"string"}}}),
    }];

    let openai_sse = "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_abc\",\"function\":{\"name\":\"workspace_write\",\"arguments\":\"{\\\"path\\\":\"}}]}}]}\n\n\
        data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"plan.md\\\"}\"}}]}}]}\n\n\
        data: {\"choices\":[],\"usage\":{\"prompt_tokens\":100,\"completion_tokens\":20,\"cost\":0.001}}\n\n\
        data: [DONE]\n\n";
    let (base_url, req_task) = spawn_mock_http_server("200 OK", "text/event-stream", openai_sse).await;

    let result = router
        .stream_completion(
            &CompletionRequest {
                provider: ProviderKind::Openrouter,
                api_key: "sk-or-demo".into(),
                base_url: Some(base_url),
                model: "anthropic/claude-sonnet-4".into(),
                system_prompt: "Be concise".into(),
                messages: vec![ChatMessage::text(MessageRole::User, "Write plan.md")],
                tools: sample_tools.clone(),
                max_tokens: 256,
            },
            |_| {},
        )
        .await
        .expect("openrouter stream succeeds");

    assert_eq!(result.tool_calls.len(), 1);
    assert_eq!(result.tool_calls[0].id, "call_abc");
    assert_eq!(result.tool_calls[0].name, "workspace_write");
    assert_eq!(result.tool_calls[0].arguments, json!({ "path": "plan.md" }));
    assert_eq!(result.cost_usd_micros, 1000);
    let raw_req = req_task.await.expect("raw req");
    assert!(raw_req.contains("workspace_write"));

    let anthropic_sse = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":30,\"cache_read_input_tokens\":70}}}\n\n\
        event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_9\",\"name\":\"workspace_write\"}}\n\n\
        event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"path\\\":\\\"a.md\\\"}\"}}\n\n\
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
                messages: vec![ChatMessage::text(MessageRole::User, "Ping")],
                tools: sample_tools.clone(),
                max_tokens: 256,
            },
            |_| {},
        )
        .await
        .expect("anthropic stream succeeds");

    assert_eq!(anth_res.tool_calls.len(), 1);
    assert_eq!(anth_res.tool_calls[0].id, "toolu_9");
    assert_eq!(anth_res.tool_calls[0].arguments, json!({ "path": "a.md" }));
    assert_eq!(anth_res.cached_tokens, 70);
    let anth_raw = anth_task.await.expect("anth req");
    assert!(anth_raw.contains("POST /v1/messages"));

    let gemini_sse = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Gemini ok\"}]}}],\"usageMetadata\":{\"promptTokenCount\":40,\"cachedContentTokenCount\":10,\"candidatesTokenCount\":8}}\n\n";
    let (gem_url, _) = spawn_mock_http_server("200 OK", "text/event-stream", gemini_sse).await;

    let gem_res = router
        .stream_completion(
            &CompletionRequest {
                provider: ProviderKind::Google,
                api_key: "gem-demo".into(),
                base_url: Some(gem_url),
                model: "gemini-2.5-flash".into(),
                system_prompt: "System".into(),
                messages: vec![ChatMessage::text(MessageRole::User, "Ping")],
                tools: sample_tools,
                max_tokens: 256,
            },
            |_| {},
        )
        .await
        .expect("gemini stream succeeds");

    assert_eq!(gem_res.content, "Gemini ok");

    let (err_url, _) = spawn_mock_http_server("401 Unauthorized", "application/json", r#"{"error":"bad key"}"#).await;
    let err = router
        .stream_completion(
            &CompletionRequest {
                provider: ProviderKind::Openai,
                api_key: "bad".into(),
                base_url: Some(err_url),
                model: "gpt-5".into(),
                system_prompt: "System".into(),
                messages: vec![ChatMessage::text(MessageRole::User, "Ping")],
                tools: Vec::new(),
                max_tokens: 64,
            },
            |_| {},
        )
        .await
        .expect_err("401 should error");

    assert!(matches!(err, LlmError::ProviderStatus { status: 401, .. }));
}
