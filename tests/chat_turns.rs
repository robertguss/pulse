use app::agent::memory::MemoryStore;
use app::agent::spend::summarize_spend;
use app::events::{
    ApprovalRequested, ApprovalResolved, ThreadCompleted, ThreadDelta, ThreadFailed, ThreadToolCompleted,
};
use app::models::{
    Approval, ApprovalStatus, Bot, Message, MessageRole, ProviderKey, ProviderKind, Thread, ThreadStatus, ToolPolicy,
    ToolPolicyLevel,
};
use app::workflows::{AgentTurnOutcome, AgentTurnWorkflow, ApprovalDecision, agent_approval_token};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{broadcast, workflow};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn spawn_sse_sequence_mock(responses: Vec<&'static str>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");

    tokio::spawn(async move {
        for sse_body in responses {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = vec![0u8; 16384];
                let _ = socket.read(&mut buf).await;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{sse_body}",
                    sse_body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        }
    });

    format!("http://{addr}")
}

#[laravel::test]
async fn thread_crud_and_message_workflow_start_work_end_to_end(app: Application) -> laravel::Result<()> {
    let bot = create!(Bot::factory() { slug: "work", name: "Work" }).await?;
    let workflows = workflow::fake();

    app.post(format!("/bots/{}/threads", bot.id))
        .form([("title", "New chat")])
        .await
        .assert_redirect();

    let thread = Thread::query().first().await?.expect("thread created");
    assert_eq!(thread.title, "New chat");

    app.patch(format!("/threads/{}", thread.id))
        .form([
            ("title", "Sprint Planning"),
            ("provider_override", "anthropic"),
            ("model_override", "claude-sonnet-4"),
        ])
        .await
        .assert_redirect();

    let updated = Thread::find_or_fail(thread.id).await?;
    assert_eq!(updated.title, "Sprint Planning");
    assert_eq!(updated.provider_override.as_deref(), Some("anthropic"));
    assert_eq!(updated.model_override.as_deref(), Some("claude-sonnet-4"));

    app.post(format!("/threads/{}/messages", thread.id))
        .form([("content_md", "Summarize open Notion sprint tasks")])
        .await
        .assert_redirect();

    app.assert_database_has(
        "messages",
        json!({
            "thread_id": thread.id,
            "role": "user",
            "content_md": "Summarize open Notion sprint tasks",
        }),
    )
    .await;

    workflows.assert_started_where::<AgentTurnWorkflow>(|run| run.thread_id == thread.id);

    app.delete(format!("/threads/{}", thread.id))
        .await
        .assert_redirect_to("/?bot=work");
    app.assert_database_count("threads", 0).await;

    Ok(())
}

#[laravel::test]
async fn agent_turn_workflow_streams_and_records_spend(app: Application) -> laravel::Result<()> {
    let temp = std::env::temp_dir().join(format!(
        "pulse-turn-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    app.swap(MemoryStore::new(&temp));
    let broadcasts = broadcast::fake();

    let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"Sprint is \"}}]}\n\n\
        data: {\"choices\":[{\"delta\":{\"content\":\"on track.\"}}]}\n\n\
        data: {\"choices\":[],\"usage\":{\"prompt_tokens\":200,\"prompt_tokens_details\":{\"cached_tokens\":50},\"completion_tokens\":12,\"cost\":0.0042}}\n\n\
        data: [DONE]\n\n";
    let base_url = spawn_sse_sequence_mock(vec![sse]).await;

    create!(ProviderKey {
        provider: ProviderKind::Custom,
        label: "Mock SSE",
        base_url: Some(base_url),
        api_key: "sk-mock",
        enabled: true,
    })
    .await?;

    let bot = create!(Bot::factory() {
        slug: "work",
        name: "Work",
        default_provider: "custom",
        default_model: "mock-model",
    })
    .await?;

    let thread = create!(Thread::factory() {
        bot_id: bot.id,
        title: "Daily Standup",
    })
    .await?;

    create!(Message::factory() {
        thread_id: thread.id,
        role: MessageRole::User,
        content_md: "How is the sprint?",
    })
    .await?;

    app.workflow(AgentTurnWorkflow { thread_id: thread.id })
        .await
        .assert_completed_with(&AgentTurnOutcome {
            thread_id: thread.id,
            status: ThreadStatus::Idle,
            steps: 1,
        });

    let finished_thread = Thread::find_or_fail(thread.id).await?;
    assert_eq!(finished_thread.status, ThreadStatus::Idle);

    let assistant = Message::query()
        .filter(Message::thread_id.eq(thread.id) & Message::role.eq(MessageRole::Assistant))
        .first()
        .await?
        .expect("assistant reply saved");

    assert_eq!(assistant.content_md, "Sprint is on track.");
    assert_eq!(assistant.input_tokens, 200);
    assert_eq!(assistant.cached_tokens, 50);
    assert_eq!(assistant.output_tokens, 12);
    assert_eq!(assistant.cost_usd_micros, 4200);
    assert!(assistant.error_text.is_none());

    broadcasts.assert_broadcasted::<ThreadDelta>();
    broadcasts.assert_broadcasted_where::<ThreadCompleted>(|event| {
        event.channels == ["private-pulse.workspace"]
            && event.payload["thread_id"] == thread.id
            && event.payload["cost_usd_micros"] == 4200
    });

    let spend = summarize_spend().await?;
    assert_eq!(spend.total_cost_usd_micros, 4200);
    assert_eq!(spend.total_cached_tokens, 50);

    let _ = std::fs::remove_dir_all(&temp);

    Ok(())
}

#[laravel::test]
async fn agent_turn_workflow_pauses_on_ask_tool_and_resumes_with_always_allow(app: Application) -> laravel::Result<()> {
    let temp = std::env::temp_dir().join(format!(
        "pulse-tool-approval-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let store = MemoryStore::new(&temp);
    app.swap(store.clone());
    let broadcasts = broadcast::fake();

    let turn_1_tool_call = "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_w1\",\"function\":{\"name\":\"workspace_write\",\"arguments\":\"{\\\"path\\\":\\\"notes.md\\\",\\\"content\\\":\\\"Approved note\\\"}\"}}]}}]}\n\n\
        data: {\"choices\":[],\"usage\":{\"prompt_tokens\":100,\"completion_tokens\":15,\"cost\":0.001}}\n\n\
        data: [DONE]\n\n";

    let turn_2_final = "data: {\"choices\":[{\"delta\":{\"content\":\"Saved notes.md cleanly.\"}}]}\n\n\
        data: {\"choices\":[],\"usage\":{\"prompt_tokens\":150,\"completion_tokens\":8,\"cost\":0.0012}}\n\n\
        data: [DONE]\n\n";

    let base_url = spawn_sse_sequence_mock(vec![turn_1_tool_call, turn_2_final]).await;

    create!(ProviderKey {
        provider: ProviderKind::Custom,
        label: "Mock Tool LLM",
        base_url: Some(base_url),
        api_key: "sk-tool",
        enabled: true,
    })
    .await?;

    let bot = create!(Bot::factory() {
        slug: "workspace",
        name: "Workspace",
        default_provider: "custom",
        default_model: "mock-model",
    })
    .await?;

    create!(ToolPolicy {
        bot_id: bot.id,
        tool_name: "workspace_write",
        policy: ToolPolicyLevel::Ask,
    })
    .await?;

    let thread = create!(Thread::factory() {
        bot_id: bot.id,
        title: "Write Note",
    })
    .await?;

    create!(Message::factory() {
        thread_id: thread.id,
        role: MessageRole::User,
        content_md: "Write Approved note to notes.md",
    })
    .await?;

    let run = app.workflow(AgentTurnWorkflow { thread_id: thread.id }).await;

    let token = agent_approval_token(run.id(), 0, 0);
    run.assert_waiting_for(&token);

    let paused_thread = Thread::find_or_fail(thread.id).await?;
    assert_eq!(paused_thread.status, ThreadStatus::AwaitingApproval);

    let approval = Approval::query()
        .filter(Approval::thread_id.eq(Some(thread.id)))
        .first()
        .await?
        .expect("inline approval created");
    assert_eq!(approval.status, ApprovalStatus::Pending);
    assert_eq!(approval.tool_name, "workspace_write");
    broadcasts.assert_broadcasted::<ApprovalRequested>();

    run.resume(token, ApprovalDecision::AlwaysAllow)
        .await
        .assert_completed_with(&AgentTurnOutcome {
            thread_id: thread.id,
            status: ThreadStatus::Idle,
            steps: 2,
        });

    let written = std::fs::read_to_string(store.bot_workspace_dir("workspace")?.join("notes.md"))?;
    assert_eq!(written, "Approved note");

    let upgraded_policy = ToolPolicy::query()
        .filter(ToolPolicy::bot_id.eq(bot.id) & ToolPolicy::tool_name.eq("workspace_write"))
        .first()
        .await?
        .expect("policy exists");
    assert_eq!(upgraded_policy.policy, ToolPolicyLevel::Allow);

    let final_approval = Approval::find_or_fail(approval.id).await?;
    assert_eq!(final_approval.status, ApprovalStatus::Approved);

    broadcasts.assert_broadcasted::<ApprovalResolved>();
    broadcasts.assert_broadcasted::<ThreadToolCompleted>();
    broadcasts.assert_broadcasted::<ThreadCompleted>();

    let _ = std::fs::remove_dir_all(&temp);

    Ok(())
}

#[laravel::test]
async fn agent_turn_workflow_records_clear_failure_when_provider_key_missing(app: Application) -> laravel::Result<()> {
    let temp = std::env::temp_dir().join(format!(
        "pulse-fail-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    app.swap(MemoryStore::new(&temp));
    let broadcasts = broadcast::fake();

    let bot = create!(Bot::factory() {
        slug: "research",
        name: "Research",
        default_provider: "openrouter",
        default_model: "google/gemini-2.5-flash",
    })
    .await?;

    let thread = create!(Thread::factory() { bot_id: bot.id }).await?;
    create!(Message::factory() {
        thread_id: thread.id,
        role: MessageRole::User,
        content_md: "Find latest news",
    })
    .await?;

    app.workflow(AgentTurnWorkflow { thread_id: thread.id })
        .await
        .assert_completed_with(&AgentTurnOutcome {
            thread_id: thread.id,
            status: ThreadStatus::Failed,
            steps: 1,
        });

    let updated = Thread::find_or_fail(thread.id).await?;
    assert_eq!(updated.status, ThreadStatus::Failed);

    let error_msg = Message::query()
        .filter(Message::thread_id.eq(thread.id) & Message::role.eq(MessageRole::Assistant))
        .first()
        .await?
        .expect("error message saved");
    assert!(
        error_msg
            .error_text
            .as_deref()
            .unwrap_or("")
            .contains("No enabled API key configured")
    );

    broadcasts.assert_broadcasted_where::<ThreadFailed>(|event| {
        event.channels == ["private-pulse.workspace"] && event.payload["thread_id"] == thread.id
    });

    let _ = std::fs::remove_dir_all(&temp);

    Ok(())
}
