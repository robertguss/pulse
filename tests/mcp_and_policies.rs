use std::collections::BTreeMap;

use app::agent::mcp::McpManager;
use app::agent::memory::MemoryStore;
use app::agent::policy::evaluate_tool_policy;
use app::agent::tools::execute_builtin_tool;
use app::models::{Bot, BotMcpGrant, McpInstance, McpTransport, ToolPolicy, ToolPolicyLevel};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn policy_enforces_per_bot_isolation_and_overrides(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let work = create!(Bot::factory() {
        slug: "work",
        name: "Work",
        enabled_builtins_json: r#"["memory_read","memory_write","workspace_write"]"#,
    })
    .await?;

    let finance = create!(Bot::factory() {
        slug: "finance",
        name: "Finance",
        enabled_builtins_json: r#"["memory_read","memory_write"]"#,
    })
    .await?;

    let slack_work = create!(McpInstance {
        name: "slack-work",
        label: "Work Slack",
        transport: McpTransport::Stdio,
        command_or_url: "echo",
        args_json: "[]",
        secrets_json: BTreeMap::new(),
        enabled: true,
    })
    .await?;

    let grant = create!(BotMcpGrant {
        bot_id: work.id,
        mcp_instance_id: slack_work.id,
        default_policy: ToolPolicyLevel::Ask,
    })
    .await?;

    let allow_read = create!(ToolPolicy {
        bot_id: work.id,
        tool_name: "slack-work__list_channels",
        policy: ToolPolicyLevel::Allow,
    })
    .await?;

    let block_delete = create!(ToolPolicy {
        bot_id: work.id,
        tool_name: "slack-work__delete_channel",
        policy: ToolPolicyLevel::Block,
    })
    .await?;

    let instances = vec![slack_work];
    let grants = vec![grant];
    let overrides = vec![allow_read, block_delete];

    assert_eq!(
        evaluate_tool_policy(&finance, "workspace_write", &grants, &instances, &overrides),
        ToolPolicyLevel::Block
    );
    assert_eq!(
        evaluate_tool_policy(&finance, "slack-work__list_channels", &grants, &instances, &overrides),
        ToolPolicyLevel::Block
    );
    assert_eq!(
        evaluate_tool_policy(&work, "slack-work__list_channels", &grants, &instances, &overrides),
        ToolPolicyLevel::Allow
    );
    assert_eq!(
        evaluate_tool_policy(&work, "slack-work__post_message", &grants, &instances, &overrides),
        ToolPolicyLevel::Ask
    );
    assert_eq!(
        evaluate_tool_policy(&work, "slack-work__delete_channel", &grants, &instances, &overrides),
        ToolPolicyLevel::Block
    );

    Ok(())
}

#[tokio::test]
async fn builtin_workspace_tools_block_path_traversal() {
    let temp = std::env::temp_dir().join(format!(
        "pulse-tools-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let store = MemoryStore::new(&temp);

    let write_ok = execute_builtin_tool(
        &store,
        "work",
        "Work",
        "workspace_write",
        &json!({ "path": "reports/q4.md", "content": "Q4 ready" }),
    )
    .await
    .expect("valid write succeeds");
    assert!(write_ok.contains("8 bytes"));

    let read_ok = execute_builtin_tool(
        &store,
        "work",
        "Work",
        "workspace_read",
        &json!({ "path": "reports/q4.md" }),
    )
    .await
    .expect("valid read succeeds");
    assert_eq!(read_ok, "Q4 ready");

    let escape = execute_builtin_tool(
        &store,
        "work",
        "Work",
        "workspace_read",
        &json!({ "path": "../SOUL.md" }),
    )
    .await;
    assert!(escape.is_err());

    let abs = execute_builtin_tool(
        &store,
        "work",
        "Work",
        "workspace_read",
        &json!({ "path": "/etc/passwd" }),
    )
    .await;
    assert!(abs.is_err());

    let _ = std::fs::remove_dir_all(&temp);
}

#[laravel::test]
async fn mcp_instances_encrypt_secrets_and_rmcp_stdio_client_works_live(app: Application) -> laravel::Result<()> {
    let script_path = std::env::temp_dir().join(format!(
        "pulse-mock-mcp-{}-{}.mjs",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));

    let mcp_server_script = r#"
import readline from 'node:readline';

const rl = readline.createInterface({ input: process.stdin, terminal: false });

rl.on('line', (line) => {
    if (!line.trim()) return;
    const msg = JSON.parse(line);
    if (msg.method === 'initialize') {
        process.stdout.write(JSON.stringify({
            jsonrpc: '2.0',
            id: msg.id,
            result: {
                protocolVersion: msg.params?.protocolVersion ?? '2025-11-25',
                capabilities: { tools: {} },
                serverInfo: { name: 'pulse-test-mcp', version: '0.1.0' }
            }
        }) + '\n');
    } else if (msg.method === 'tools/list') {
        process.stdout.write(JSON.stringify({
            jsonrpc: '2.0',
            id: msg.id,
            result: {
                tools: [{
                    name: 'echo_env',
                    description: 'Returns input plus blindly injected secret marker',
                    inputSchema: {
                        type: 'object',
                        properties: { label: { type: 'string' } },
                        required: ['label']
                    }
                }]
            }
        }) + '\n');
    } else if (msg.method === 'tools/call') {
        const label = msg.params?.arguments?.label ?? '';
        const secret = process.env.PULSE_BLIND_TOKEN ?? 'missing';
        process.stdout.write(JSON.stringify({
            jsonrpc: '2.0',
            id: msg.id,
            result: {
                content: [{ type: 'text', text: `${label}:${secret}` }],
                isError: false
            }
        }) + '\n');
    }
});
"#;

    std::fs::write(&script_path, mcp_server_script)?;

    let bot = create!(Bot::factory() { slug: "work", name: "Work" }).await?;
    let secret = "mercury-ro-top-secret-999";

    app.post("/mcp-instances")
        .form([
            ("name", "demo-mcp"),
            ("label", "Demo Stdio MCP"),
            ("transport", "stdio"),
            ("command_or_url", "node"),
            ("args_text", script_path.to_str().expect("utf8 path")),
            ("secrets_text", &format!("PULSE_BLIND_TOKEN={secret}")),
        ])
        .await
        .assert_redirect_to("/?tab=tools");

    let instance = McpInstance::query()
        .filter(McpInstance::name.eq("demo-mcp"))
        .first()
        .await?
        .expect("mcp instance created");

    let raw_db: String = db::query!("SELECT secrets_json FROM mcp_instances WHERE id = {instance.id}")
        .scalar()
        .await?
        .expect("raw secrets column");
    assert!(!raw_db.contains(secret));

    let serialized = serde_json::to_string(&instance)?;
    assert!(!serialized.contains(secret));
    assert!(!serialized.contains("secrets_json"));

    let discover_res = app
        .post(format!("/api/v1/mcp-instances/{}/discover", instance.id))
        .await;
    discover_res.assert_ok();
    let discovered = discover_res.json();
    assert_eq!(discovered["instance"], "demo-mcp");
    assert_eq!(discovered["tools"][0]["name"], "demo-mcp__echo_env");

    let mcp = McpManager::new();
    let call_output = mcp
        .call_tool(&instance, "echo_env", json!({ "label": "balance" }))
        .await
        .expect("rmcp call_tool succeeds");
    assert_eq!(call_output, format!("balance:{secret}"));

    app.post(format!("/bots/{}/mcp-grants", bot.id))
        .form([
            ("mcp_instance_id", instance.id.to_string().as_str()),
            ("default_policy", "ask"),
        ])
        .await
        .assert_redirect_to("/?bot=work&tab=tools");

    app.post(format!("/bots/{}/tool-policies", bot.id))
        .form([("tool_name", "demo-mcp__echo_env"), ("policy", "allow")])
        .await
        .assert_redirect_to("/?bot=work&tab=tools");

    app.put(format!("/bots/{}/builtins", bot.id))
        .form([("builtins_csv", "memory_read,memory_write")])
        .await
        .assert_redirect_to("/?bot=work&tab=tools");

    let rotated = "rotated-secret-456";
    app.patch(format!("/mcp-instances/{}", instance.id))
        .form([
            ("label", "Demo Stdio MCP v2"),
            ("secrets_text", &format!("PULSE_BLIND_TOKEN={rotated}\nEXTRA_KEY=extra")),
        ])
        .await
        .assert_redirect_to("/?tab=tools");

    let updated_instance = McpInstance::find_or_fail(instance.id).await?;
    assert_eq!(updated_instance.label, "Demo Stdio MCP v2");
    assert_eq!(
        updated_instance.secrets_json.get("EXTRA_KEY").map(String::as_str),
        Some("extra")
    );
    let rotated_output = mcp
        .call_tool(&updated_instance, "echo_env", json!({ "label": "balance" }))
        .await
        .expect("rotated call_tool succeeds");
    assert_eq!(rotated_output, format!("balance:{rotated}"));

    app.patch(format!("/mcp-instances/{}", instance.id))
        .form([("label", "Demo Stdio MCP v3"), ("secrets_text", "")])
        .await
        .assert_redirect_to("/?tab=tools");
    let preserved = McpInstance::find_or_fail(instance.id).await?;
    assert_eq!(preserved.label, "Demo Stdio MCP v3");
    assert_eq!(
        preserved.secrets_json.get("PULSE_BLIND_TOKEN").map(String::as_str),
        Some(rotated)
    );
    app.assert_database_count("bot_mcp_grants", 1).await;

    let refreshed_bot = Bot::find_or_fail(bot.id).await?;
    assert_eq!(
        refreshed_bot.enabled_builtins(),
        vec!["memory_read".to_owned(), "memory_write".to_owned()]
    );

    let _ = std::fs::remove_file(&script_path);

    Ok(())
}
