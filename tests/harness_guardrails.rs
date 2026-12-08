use std::sync::{Arc, Mutex};

use app::agent::context::{TOOL_OUTPUT_OFFLOAD_BYTES, offload_large_tool_output};
use app::agent::guardrails::check_spend_caps;
use app::agent::memory::MemoryStore;
use app::agent::routines::dispatch_due_routines;
use app::models::{
    Bot, Message, MessageRole, ProviderKey, ProviderKind, Routine, Thread, ThreadStatus, WorkspaceSetting,
};
use app::workflows::{AgentTurnOutcome, AgentTurnWorkflow};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::workflow;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Notify;

async fn spawn_capturing_sse_mock(responses: Vec<&'static str>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let requests = Arc::new(Mutex::new(Vec::new()));
    let requests_clone = Arc::clone(&requests);

    tokio::spawn(async move {
        for sse_body in responses {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut raw = Vec::new();
                let mut chunk = [0u8; 4096];
                let mut header_end = None;
                let mut content_length = 0usize;

                while let Ok(n) = socket.read(&mut chunk).await {
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&chunk[..n]);
                    if header_end.is_none()
                        && let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                    {
                        header_end = Some(pos + 4);
                        let header_str = String::from_utf8_lossy(&raw[..pos]);
                        for line in header_str.lines() {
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

                if let Some(end) = header_end {
                    requests_clone
                        .lock()
                        .expect("lock")
                        .push(String::from_utf8_lossy(&raw[end..]).into_owned());
                }

                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{sse_body}",
                    sse_body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        }
    });

    (format!("http://{addr}"), requests)
}

#[laravel::test]
async fn spend_caps_and_kill_switch_halt_llm_calls_and_routines(app: Application) -> laravel::Result<()> {
    let temp = std::env::temp_dir().join(format!(
        "pulse-guardrails-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    app.swap(MemoryStore::new(&temp));

    app.patch("/settings/guardrails")
        .form([("hourly_spend_cap_usd", "0.01"), ("daily_spend_cap_usd", "1.00")])
        .await
        .assert_redirect_to("/?tab=settings");

    let settings = WorkspaceSetting::query().first().await?.expect("settings saved");
    assert_eq!(settings.hourly_spend_cap_micros, Some(10_000));
    assert_eq!(settings.daily_spend_cap_micros, Some(1_000_000));

    let bot = create!(Bot::factory() {
        slug: "work",
        name: "Work",
        default_provider: "custom",
        default_model: "mock-model",
    })
    .await?;
    let thread = create!(Thread::factory() { bot_id: bot.id }).await?;

    create!(Message::factory() {
        thread_id: thread.id,
        role: MessageRole::Assistant,
        content_md: "Prior costly reply",
        cost_usd_micros: 15_000,
    })
    .await?;

    create!(Message::factory() {
        thread_id: thread.id,
        role: MessageRole::User,
        content_md: "Should be stopped by cap",
    })
    .await?;

    app.workflow(AgentTurnWorkflow { thread_id: thread.id })
        .await
        .assert_completed_with(&AgentTurnOutcome {
            thread_id: thread.id,
            status: ThreadStatus::Failed,
            steps: 1,
        });

    let err_msg = Message::query()
        .filter(Message::thread_id.eq(thread.id) & Message::error_text.is_not_null())
        .first()
        .await?
        .expect("cap error saved");
    assert!(err_msg.error_text.as_deref().unwrap_or("").contains("Hourly spend cap"));

    app.travel(2.hours());
    assert!(check_spend_caps().await?.is_ok());

    let workflows = workflow::fake();
    let due_at = (laravel::now() - 5.minutes()).timestamp();
    let routine = create!(Routine::factory() {
        bot_id: bot.id,
        name: "Nightly Digest",
        enabled: true,
        next_run_at: Some(due_at),
    })
    .await?;

    app.post("/settings/kill-switch").await.assert_redirect();
    assert_eq!(dispatch_due_routines().await?, 0);

    app.post(format!("/routines/{}/runs", routine.id))
        .await
        .assert_redirect_to("/?bot=work&tab=routines");
    workflows.assert_nothing_started();

    app.post("/settings/kill-switch").await.assert_redirect();
    assert_eq!(dispatch_due_routines().await?, 1);
    workflows.assert_started::<AgentTurnWorkflow>();

    let _ = std::fs::remove_dir_all(&temp);

    Ok(())
}

#[laravel::test]
async fn double_texting_preserves_awaiting_approval_and_steers_running_turns(app: Application) -> laravel::Result<()> {
    let temp = std::env::temp_dir().join(format!(
        "pulse-steer-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    app.swap(MemoryStore::new(&temp));

    let bot = create!(Bot::factory() {
        slug: "work",
        name: "Work",
        default_provider: "custom",
        default_model: "mock-model",
    })
    .await?;
    let mut thread = create!(Thread::factory() {
        bot_id: bot.id,
        status: ThreadStatus::AwaitingApproval,
    })
    .await?;

    {
        let workflows = workflow::fake();

        app.post(format!("/threads/{}/messages", thread.id))
            .form([("content_md", "Also include Q4 dates")])
            .await
            .assert_redirect();

        let after_approval_msg = Thread::find_or_fail(thread.id).await?;
        assert_eq!(after_approval_msg.status, ThreadStatus::AwaitingApproval);

        update!(thread {
            status: ThreadStatus::Idle,
        })
        .await?;

        app.post(format!("/threads/{}/messages", thread.id))
            .form([("content_md", "Second follow-up")])
            .await
            .assert_redirect();

        workflows.assert_started_where::<AgentTurnWorkflow>(|run| run.thread_id == thread.id);
        app.assert_database_count("messages", 2).await;
    }

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let captured = Arc::new(Mutex::new(Vec::new()));
    let captured_clone = Arc::clone(&captured);
    let first_req_arrived = Arc::new(Notify::new());
    let first_req_arrived_srv = Arc::clone(&first_req_arrived);
    let release_first_resp = Arc::new(Notify::new());
    let release_first_resp_srv = Arc::clone(&release_first_resp);

    tokio::spawn(async move {
        let replies = [
            "data: {\"choices\":[{\"delta\":{\"content\":\"First draft\"}}]}\n\n\
             data: {\"choices\":[],\"usage\":{\"prompt_tokens\":40,\"completion_tokens\":4,\"cost\":0.0001}}\n\n\
             data: [DONE]\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"Pivoted to Q1\"}}]}\n\n\
             data: {\"choices\":[],\"usage\":{\"prompt_tokens\":60,\"completion_tokens\":5,\"cost\":0.0001}}\n\n\
             data: [DONE]\n\n",
        ];

        for (idx, sse_body) in replies.iter().enumerate() {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut raw = Vec::new();
                let mut chunk = [0u8; 4096];
                let mut header_end = None;
                let mut content_length = 0usize;

                while let Ok(n) = socket.read(&mut chunk).await {
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&chunk[..n]);
                    if header_end.is_none()
                        && let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                    {
                        header_end = Some(pos + 4);
                        let header_str = String::from_utf8_lossy(&raw[..pos]);
                        for line in header_str.lines() {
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

                if let Some(end) = header_end {
                    captured_clone
                        .lock()
                        .expect("lock")
                        .push(String::from_utf8_lossy(&raw[end..]).into_owned());
                }

                if idx == 0 {
                    first_req_arrived_srv.notify_one();
                    release_first_resp_srv.notified().await;
                }

                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{sse_body}",
                    sse_body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        }
    });

    create!(ProviderKey {
        provider: ProviderKind::Custom,
        label: "Mock Steer",
        base_url: Some(format!("http://{addr}")),
        api_key: "sk-steer",
        enabled: true,
    })
    .await?;

    let steer_thread = create!(Thread::factory() { bot_id: bot.id }).await?;
    create!(Message::factory() {
        thread_id: steer_thread.id,
        role: MessageRole::User,
        content_md: "Draft Q4 roadmap",
    })
    .await?;

    let steer_thread_id = steer_thread.id;
    let wf_fut = app.workflow(AgentTurnWorkflow {
        thread_id: steer_thread_id,
    });
    let inject_fut = async {
        first_req_arrived.notified().await;
        create!(Message::factory() {
            thread_id: steer_thread_id,
            role: MessageRole::User,
            content_md: "Actually pivot to Q1 milestones",
        })
        .await
        .expect("insert mid-flight steering message");
        release_first_resp.notify_one();
    };

    let (wf_result, ()) = tokio::join!(wf_fut, inject_fut);
    wf_result.assert_completed_with(&AgentTurnOutcome {
        thread_id: steer_thread_id,
        status: ThreadStatus::Idle,
        steps: 2,
    });

    let reqs = captured.lock().expect("lock");
    assert_eq!(reqs.len(), 2);
    assert!(!reqs[0].contains("Actually pivot to Q1 milestones"));
    assert!(reqs[1].contains("Actually pivot to Q1 milestones"));

    let _ = std::fs::remove_dir_all(&temp);

    Ok(())
}

#[laravel::test]
async fn large_tool_output_offloads_to_workspace_and_thread_compacts_cleanly(app: Application) -> laravel::Result<()> {
    let temp = std::env::temp_dir().join(format!(
        "pulse-context-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let store = MemoryStore::new(&temp);
    app.swap(store.clone());

    let bot = create!(Bot::factory() {
        slug: "work",
        name: "Work",
        default_provider: "custom",
        default_model: "mock-model",
    })
    .await?;

    let small = offload_large_tool_output(&store, &bot, 9, "exa-web__web_search_exa", "c1", "short".to_owned()).await?;
    assert_eq!(small, "short");

    let big_body = "A".repeat(TOOL_OUTPUT_OFFLOAD_BYTES + 4_000);
    let offloaded = offload_large_tool_output(
        &store,
        &bot,
        9,
        "notion-work__notion-fetch",
        "call_99",
        big_body.clone(),
    )
    .await?;
    assert!(offloaded.len() < 3_500);
    assert!(offloaded.contains("tool-outputs/t9-notion-work__notion-fetch-call_99.txt"));
    assert!(offloaded.contains("workspace_read"));

    let saved_file = store
        .bot_workspace_dir("work")?
        .join("tool-outputs/t9-notion-work__notion-fetch-call_99.txt");
    assert_eq!(std::fs::read_to_string(&saved_file)?, big_body);

    let compact_sse = "data: {\"choices\":[{\"delta\":{\"content\":\"Summary: agreed on Launch Date Jan 15.\"}}]}\n\n\
        data: {\"choices\":[],\"usage\":{\"prompt_tokens\":100,\"completion_tokens\":12,\"cost\":0.0005}}\n\n\
        data: [DONE]\n\n";
    let followup_sse = "data: {\"choices\":[{\"delta\":{\"content\":\"Confirmed Jan 15.\"}}]}\n\n\
        data: {\"choices\":[],\"usage\":{\"prompt_tokens\":80,\"completion_tokens\":6,\"cost\":0.0003}}\n\n\
        data: [DONE]\n\n";

    let (base_url, captured_requests) = spawn_capturing_sse_mock(vec![compact_sse, followup_sse]).await;

    create!(ProviderKey {
        provider: ProviderKind::Custom,
        label: "Mock Compactor",
        base_url: Some(base_url),
        api_key: "sk-compact",
        enabled: true,
    })
    .await?;

    let thread = create!(Thread::factory() { bot_id: bot.id }).await?;
    let mut ids = Vec::new();
    let m1 = create!(Message::factory() {
        thread_id: thread.id,
        role: MessageRole::User,
        content_md: "Turn message #1 secret-marker-1",
    })
    .await?;
    ids.push(m1.id);
    let m2 = create!(Message::factory() {
        thread_id: thread.id,
        role: MessageRole::Assistant,
        content_md: "",
        tool_calls_json: Some("[{\"id\":\"tc1\",\"name\":\"workspace_read\",\"arguments\":{}}]".to_owned()),
    })
    .await?;
    ids.push(m2.id);
    let m3 = create!(Message::factory() {
        thread_id: thread.id,
        role: MessageRole::Tool,
        content_md: "Tool output #1",
        tool_call_id: Some("tc1".to_owned()),
    })
    .await?;
    ids.push(m3.id);
    let m4 = create!(Message::factory() {
        thread_id: thread.id,
        role: MessageRole::Tool,
        content_md: "Tool output #2",
        tool_call_id: Some("tc2".to_owned()),
    })
    .await?;
    ids.push(m4.id);
    for i in 5..=9 {
        let role = if i % 2 == 1 {
            MessageRole::Assistant
        } else {
            MessageRole::User
        };
        let msg = create!(Message::factory() {
            thread_id: thread.id,
            role,
            content_md: format!("Turn message #{i} secret-marker-{i}"),
        })
        .await?;
        ids.push(msg.id);
    }

    app.post(format!("/threads/{}/compact", thread.id))
        .await
        .assert_redirect_to(format!("/?bot=work&thread={}&tab=chat", thread.id));

    let compacted = Thread::find_or_fail(thread.id).await?;
    assert_eq!(compacted.compacted_through_message_id, Some(ids[0]));
    assert_eq!(
        compacted.compacted_summary.as_deref(),
        Some("Summary: agreed on Launch Date Jan 15.")
    );

    create!(Message::factory() {
        thread_id: thread.id,
        role: MessageRole::User,
        content_md: "Confirm launch date",
    })
    .await?;

    app.workflow(AgentTurnWorkflow { thread_id: thread.id })
        .await
        .assert_completed_with(&AgentTurnOutcome {
            thread_id: thread.id,
            status: ThreadStatus::Idle,
            steps: 1,
        });

    let reqs = captured_requests.lock().expect("lock");
    assert_eq!(reqs.len(), 2);
    assert!(reqs[1].contains("Summary: agreed on Launch Date Jan 15."));
    assert!(!reqs[1].contains("secret-marker-1"));
    assert!(reqs[1].contains("Tool output #2"));
    assert!(reqs[1].contains("secret-marker-9"));

    let _ = std::fs::remove_dir_all(&temp);

    Ok(())
}
