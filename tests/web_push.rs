use std::sync::{Arc, Mutex};

use app::agent::push::{PushNotifier, PushPayload, generate_vapid_keypair};
use app::events::{ApprovalRequested, ThreadCompleted};
use app::models::{Bot, Message, MessageRole, PushSubscription, Thread, ThreadSource};
use ct_codecs::{Base64UrlSafeNoPadding, Encoder};
use laravel::model::create;
use laravel::testing::prelude::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const TEST_P256DH: &str = "BGa4N1PI79lboMR_YrwCiCsgp35DRvedt7opHcf0yM3iOBTSoQYqQLwWxAfRKE6tsDnReWmhsImkhDF_DBdkNSU";
const TEST_AUTH: &str = "EvcWjEgzr4rbvhfi3yds0A";

#[derive(Clone, Debug)]
struct CapturedPush {
    headers: String,
    body: Vec<u8>,
}

async fn spawn_mock_push_service(
    status_line: &'static str,
    expected_requests: usize,
) -> (String, Arc<Mutex<Vec<CapturedPush>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind push mock");
    let addr = listener.local_addr().expect("addr");
    let captured = Arc::new(Mutex::new(Vec::new()));
    let captured_clone = Arc::clone(&captured);

    tokio::spawn(async move {
        for _ in 0..expected_requests {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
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
                let headers = String::from_utf8_lossy(&raw[..end]).into_owned();
                let body = raw[end..].to_vec();
                captured_clone
                    .lock()
                    .expect("lock")
                    .push(CapturedPush { headers, body });
            }

            let resp = format!("HTTP/1.1 {status_line}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            let _ = socket.write_all(resp.as_bytes()).await;
            let _ = socket.shutdown().await;
        }
    });

    (format!("http://{addr}/push/sub-1"), captured)
}

fn vapid_enabled_app() -> Application {
    let (pub_key, priv_key) = generate_vapid_keypair().expect("vapid keypair");
    app::testing::configure()
        .with_envs([
            ("VAPID_PUBLIC_KEY", pub_key.as_str()),
            ("VAPID_PRIVATE_KEY", priv_key.as_str()),
            ("VAPID_SUBJECT", "mailto:owner@example.com"),
        ])
        .create()
}

#[test]
fn vapid_keypair_generator_produces_valid_p256_keys() {
    let (public_key, private_key) = generate_vapid_keypair().expect("keypair");
    assert_eq!(private_key.len(), 43);
    assert_eq!(public_key.len(), 87);

    let derived = sad_web_push::VapidSignatureBuilder::from_base64_no_sub(&private_key)
        .expect("valid private key")
        .get_public_key();
    let encoded = Base64UrlSafeNoPadding::encode_to_string(derived).expect("encode");
    assert_eq!(encoded, public_key);
}

#[laravel::test]
async fn push_subscription_crud_encrypts_auth_and_deduplicates_endpoint(app: Application) -> laravel::Result<()> {
    app.post("/push-subscriptions")
        .json(json!({
            "device_label": "Mac Chrome",
            "endpoint": "https://fcm.googleapis.com/fcm/send/sub-abc",
            "p256dh": TEST_P256DH,
            "auth": TEST_AUTH,
        }))
        .await
        .assert_redirect_to("/?tab=settings");

    let saved = PushSubscription::query().first().await?.expect("subscription saved");
    assert_eq!(saved.device_label, "Mac Chrome");
    assert_eq!(saved.auth.as_str(), TEST_AUTH);

    let serialized = serde_json::to_value(&saved)?;
    assert!(serialized.get("auth").is_none());

    app.post("/push-subscriptions")
        .json(json!({
            "device_label": "Robert's MacBook",
            "endpoint": "https://fcm.googleapis.com/fcm/send/sub-abc",
            "p256dh": TEST_P256DH,
            "auth": TEST_AUTH,
        }))
        .await
        .assert_redirect_to("/?tab=settings");

    app.assert_database_count("push_subscriptions", 1).await;
    let updated = PushSubscription::find_or_fail(saved.id).await?;
    assert_eq!(updated.device_label, "Robert's MacBook");

    app.delete(format!("/push-subscriptions/{}", saved.id))
        .await
        .assert_redirect_to("/?tab=settings");
    app.assert_database_count("push_subscriptions", 0).await;

    Ok(())
}

#[laravel::test(app = vapid_enabled_app)]
async fn push_listeners_deliver_encrypted_vapid_alerts_for_approvals_and_routines_only(
    app: Application,
) -> laravel::Result<()> {
    app.swap(PushNotifier::for_testing());

    let (endpoint, captured) = spawn_mock_push_service("201 Created", 2).await;
    create!(PushSubscription {
        device_label: "iPhone PWA",
        endpoint,
        p256dh: TEST_P256DH,
        auth: TEST_AUTH,
    })
    .await?;

    let bot = create!(Bot::factory() {
        slug: "work",
        name: "Work",
        avatar_emoji: "💼",
    })
    .await?;

    let chat_thread = create!(Thread::factory() {
        bot_id: bot.id,
        title: "Interactive Chat",
        source: ThreadSource::Chat,
    })
    .await?;
    let chat_msg = create!(Message::factory() {
        thread_id: chat_thread.id,
        role: MessageRole::Assistant,
        content_md: "Interactive reply should not trigger push.",
    })
    .await?;

    ThreadCompleted {
        thread_id: chat_thread.id,
        bot_id: bot.id,
        message_id: chat_msg.id,
        input_tokens: 10,
        cached_tokens: 0,
        output_tokens: 5,
        cost_usd_micros: 100,
    }
    .dispatch()
    .await?;
    assert_eq!(captured.lock().expect("lock").len(), 0);

    ApprovalRequested {
        approval_id: 42,
        bot_id: bot.id,
        thread_id: Some(chat_thread.id),
        tool_name: "slack-work__post_message".to_owned(),
        tool_args_json: "{}".to_owned(),
    }
    .dispatch()
    .await?;

    let routine_thread = create!(Thread::factory() {
        bot_id: bot.id,
        title: "Morning Brief · Dec 8",
        source: ThreadSource::Routine,
    })
    .await?;
    let routine_msg = create!(Message::factory() {
        thread_id: routine_thread.id,
        role: MessageRole::Assistant,
        content_md: "Three sprint PRs await review.",
    })
    .await?;

    ThreadCompleted {
        thread_id: routine_thread.id,
        bot_id: bot.id,
        message_id: routine_msg.id,
        input_tokens: 20,
        cached_tokens: 0,
        output_tokens: 10,
        cost_usd_micros: 200,
    }
    .dispatch()
    .await?;

    let deliveries = captured.lock().expect("lock").clone();
    assert_eq!(deliveries.len(), 2);

    for item in &deliveries {
        let lower = item.headers.to_ascii_lowercase();
        assert!(lower.contains("content-encoding: aes128gcm"));
        assert!(lower.contains("authorization: vapid t="));
        assert!(!item.body.is_empty());
    }

    Ok(())
}

#[laravel::test(app = vapid_enabled_app)]
async fn push_notifier_prunes_stale_subscription_on_410_gone(app: Application) -> laravel::Result<()> {
    let notifier = PushNotifier::for_testing();
    app.swap(notifier.clone());

    let (endpoint, _captured) = spawn_mock_push_service("410 Gone", 1).await;
    create!(PushSubscription {
        device_label: "Old iPhone",
        endpoint,
        p256dh: TEST_P256DH,
        auth: TEST_AUTH,
    })
    .await?;

    let summary = notifier
        .send_to_all(&PushPayload {
            title: "Pulse".to_owned(),
            body: "Ping".to_owned(),
            url: "/".to_owned(),
            tag: "test".to_owned(),
        })
        .await?;

    assert_eq!(summary.sent, 0);
    assert_eq!(summary.pruned, 1);
    app.assert_database_count("push_subscriptions", 0).await;

    Ok(())
}
