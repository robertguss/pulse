use std::time::Duration;

use laravel::container::Inject;
use laravel::model::{create, update};
use laravel::queue::Queueable;
use laravel::time::Timestamp;
use laravel::workflow::{Run, RunId, Token, workflow};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::agent::context::offload_large_tool_output;
use crate::agent::guardrails::check_spend_caps;
use crate::agent::llm::{ChatMessage, CompletionRequest, LlmRouter};
use crate::agent::mcp::McpManager;
use crate::agent::memory::{MemoryStore, build_system_prompt};
use crate::agent::policy::{evaluate_tool_policy, parse_mcp_tool_name, upsert_tool_policy};
use crate::agent::tools::{ToolCallRequest, builtin_tool_definitions, execute_builtin_tool, is_builtin_tool};
use crate::events::{
    ApprovalRequested, ApprovalResolved, ThreadCompleted, ThreadDelta, ThreadFailed, ThreadToolCompleted,
};
use crate::models::{
    Approval, ApprovalStatus, Bot, BotMcpGrant, McpInstance, Message, MessageRole, ProviderKey, ProviderKind, Thread,
    ThreadStatus, ToolPolicy, ToolPolicyLevel,
};
use crate::workflows::ApprovalDecision;

const MAX_AGENT_STEPS: usize = 8;

pub fn agent_approval_token(run_id: RunId, step: usize, call_idx: usize) -> Token<ApprovalDecision> {
    Token::new(format!("pulse.agent.{run_id}.{step}.{call_idx}"))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTurnOutcome {
    pub thread_id: i64,
    pub status: ThreadStatus,
    pub steps: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
enum LlmTurnStep {
    Completed { message_id: i64 },
    Steered,
    ToolCalls { bot_id: i64, calls: Vec<ToolCallRequest> },
    Failed,
}

#[derive(Queueable)]
pub struct AgentTurnWorkflow {
    pub thread_id: i64,
}

#[workflow(name = "pulse.agent_turn")]
impl AgentTurnWorkflow {
    async fn handle(
        self,
        run: &Run,
        llm: Inject<LlmRouter>,
        memory: Inject<MemoryStore>,
        mcp: Inject<McpManager>,
    ) -> laravel::Result<AgentTurnOutcome> {
        let mut steps_taken = 0;

        for step in 0..MAX_AGENT_STEPS {
            steps_taken = step + 1;
            let turn_outcome = run
                .step(format!("llm turn {step}"), async {
                    execute_llm_turn(self.thread_id, &llm, &memory, &mcp).await
                })
                .await?;

            match turn_outcome {
                LlmTurnStep::Completed { .. } => {
                    return Ok(AgentTurnOutcome {
                        thread_id: self.thread_id,
                        status: ThreadStatus::Idle,
                        steps: steps_taken,
                    });
                }
                LlmTurnStep::Steered => {
                    continue;
                }
                LlmTurnStep::Failed => {
                    return Ok(AgentTurnOutcome {
                        thread_id: self.thread_id,
                        status: ThreadStatus::Failed,
                        steps: steps_taken,
                    });
                }
                LlmTurnStep::ToolCalls { bot_id, calls } => {
                    for (call_idx, call) in calls.into_iter().enumerate() {
                        let policy = run
                            .step(format!("policy {step}.{call_idx}"), async {
                                evaluate_policy_for_bot(bot_id, &call.name).await
                            })
                            .await?;

                        let permitted = match policy {
                            ToolPolicyLevel::Allow => true,
                            ToolPolicyLevel::Block => {
                                run.step(format!("record block {step}.{call_idx}"), async {
                                    save_tool_message(
                                        self.thread_id,
                                        bot_id,
                                        &call.id,
                                        &call.name,
                                        format!("Tool '{}' is blocked by policy.", call.name),
                                    )
                                    .await
                                })
                                .await?;
                                false
                            }
                            ToolPolicyLevel::Ask => {
                                let token = agent_approval_token(run.id(), step, call_idx);
                                let token_str = format!("pulse.agent.{}.{step}.{call_idx}", run.id());
                                let run_id_str = run.id().to_string();

                                let approval_id = run
                                    .step(format!("request approval {step}.{call_idx}"), async {
                                        let mut thread = Thread::find_or_fail(self.thread_id).await?;
                                        update!(thread {
                                            status: ThreadStatus::AwaitingApproval,
                                        })
                                        .await?;

                                        let approval = create!(Approval {
                                            bot_id,
                                            thread_id: Some(self.thread_id),
                                            workflow_run_id: run_id_str.clone(),
                                            resume_token: token_str.clone(),
                                            tool_name: call.name.clone(),
                                            tool_args_json: call.arguments.to_string(),
                                            status: ApprovalStatus::Pending,
                                            decided_at: None::<Timestamp>,
                                        })
                                        .await?;

                                        ApprovalRequested {
                                            approval_id: approval.id,
                                            bot_id,
                                            thread_id: Some(self.thread_id),
                                            tool_name: approval.tool_name.clone(),
                                            tool_args_json: approval.tool_args_json.clone(),
                                        }
                                        .dispatch()
                                        .await?;

                                        Ok(approval.id)
                                    })
                                    .await?;

                                let decision = run.wait_for(token).await?;

                                let approved = run
                                    .step(format!("finalize approval {step}.{call_idx}"), async {
                                        let mut approval = Approval::find_or_fail(approval_id).await?;
                                        let final_status = match decision {
                                            ApprovalDecision::Approved | ApprovalDecision::AlwaysAllow => {
                                                ApprovalStatus::Approved
                                            }
                                            ApprovalDecision::Denied => ApprovalStatus::Denied,
                                        };

                                        update!(approval {
                                            status: final_status,
                                            decided_at: Some(laravel::now()),
                                        })
                                        .await?;

                                        if decision == ApprovalDecision::AlwaysAllow {
                                            upsert_tool_policy(bot_id, &call.name, ToolPolicyLevel::Allow).await?;
                                        }

                                        let mut thread = Thread::find_or_fail(self.thread_id).await?;
                                        update!(thread {
                                            status: ThreadStatus::Running,
                                        })
                                        .await?;

                                        ApprovalResolved {
                                            approval_id: approval.id,
                                            bot_id,
                                            thread_id: Some(self.thread_id),
                                            tool_name: approval.tool_name.clone(),
                                            status: final_status,
                                        }
                                        .dispatch()
                                        .await?;

                                        Ok(final_status == ApprovalStatus::Approved)
                                    })
                                    .await?;

                                if !approved {
                                    run.step(format!("record denial {step}.{call_idx}"), async {
                                        save_tool_message(
                                            self.thread_id,
                                            bot_id,
                                            &call.id,
                                            &call.name,
                                            format!("Owner denied tool '{}'.", call.name),
                                        )
                                        .await
                                    })
                                    .await?;
                                }

                                approved
                            }
                        };

                        if permitted {
                            run.step(format!("execute tool {step}.{call_idx}"), async {
                                let bot = Bot::find_or_fail(bot_id).await?;
                                let raw_output =
                                    run_authorized_tool(bot_id, &call.name, &call.arguments, &memory, &mcp).await?;
                                let output = offload_large_tool_output(
                                    &memory,
                                    &bot,
                                    self.thread_id,
                                    &call.name,
                                    &call.id,
                                    raw_output,
                                )
                                .await?;

                                save_tool_message(self.thread_id, bot_id, &call.id, &call.name, output).await
                            })
                            .await?;
                        }
                    }
                }
            }
        }

        run.step("mark max steps complete", async {
            let mut thread = Thread::find_or_fail(self.thread_id).await?;
            update!(thread {
                status: ThreadStatus::Idle,
                last_message_at: Some(laravel::now()),
            })
            .await?;
            Ok(())
        })
        .await?;

        Ok(AgentTurnOutcome {
            thread_id: self.thread_id,
            status: ThreadStatus::Idle,
            steps: steps_taken,
        })
    }
}

async fn execute_llm_turn(
    thread_id: i64,
    llm: &LlmRouter,
    memory: &MemoryStore,
    mcp: &McpManager,
) -> laravel::Result<LlmTurnStep> {
    let mut thread = Thread::find_or_fail(thread_id).await?;
    let bot = Bot::find_or_fail(thread.bot_id).await?;

    update!(thread {
        status: ThreadStatus::Running,
    })
    .await?;

    let provider_name = thread
        .provider_override
        .clone()
        .unwrap_or_else(|| bot.default_provider.clone());
    let model_name = thread
        .model_override
        .clone()
        .unwrap_or_else(|| bot.default_model.clone());

    let Some(provider_kind) = ProviderKind::from_name(&provider_name) else {
        record_failure(
            &mut thread,
            &bot,
            &provider_name,
            &model_name,
            format!("Unsupported provider '{provider_name}'."),
        )
        .await?;
        return Ok(LlmTurnStep::Failed);
    };

    if let Err(cap_message) = check_spend_caps().await? {
        record_failure(&mut thread, &bot, provider_kind.as_str(), &model_name, cap_message).await?;
        return Ok(LlmTurnStep::Failed);
    }

    let key = ProviderKey::query()
        .filter(ProviderKey::provider.eq(provider_kind) & ProviderKey::enabled.eq(true))
        .order_by(ProviderKey::id.desc())
        .first()
        .await?;

    let Some(provider_key) = key else {
        record_failure(
            &mut thread,
            &bot,
            provider_kind.as_str(),
            &model_name,
            format!(
                "No enabled API key configured for '{}'. Add one in Providers & Spend.",
                provider_kind.as_str()
            ),
        )
        .await?;
        return Ok(LlmTurnStep::Failed);
    };

    let user_md = memory.read_user_md().await?;
    let bot_memory = memory
        .read_bot_memory(&bot.slug, &bot.name, bot.description.as_deref())
        .await?;

    let system_prompt = build_system_prompt(&bot.name, &user_md, &bot_memory.soul_md, &bot_memory.memory_md);

    let cutoff_id = thread.compacted_through_message_id.unwrap_or(0);
    let history = Message::query()
        .filter(Message::thread_id.eq(thread.id) & Message::error_text.is_null() & Message::id.gt(cutoff_id))
        .order_by(Message::id.asc())
        .get()
        .await?;
    let last_seen_message_id = history.last().map(|msg| msg.id).unwrap_or(cutoff_id);

    let mut chat_messages: Vec<ChatMessage> = Vec::with_capacity(history.len() + 1);
    if let Some(summary) = thread
        .compacted_summary
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        chat_messages.push(ChatMessage {
            role: MessageRole::User,
            content: format!("[Compacted summary of earlier conversation]\n{summary}"),
            tool_calls: Vec::new(),
            tool_call_id: None,
        });
    }

    chat_messages.extend(history.into_iter().map(|msg| {
        let tool_calls = msg
            .tool_calls_json
            .as_deref()
            .and_then(|raw| serde_json::from_str(raw).ok())
            .unwrap_or_default();

        ChatMessage {
            role: msg.role,
            content: msg.content_md,
            tool_calls,
            tool_call_id: msg.tool_call_id,
        }
    }));

    let tools = collect_visible_tools(&bot, mcp).await?;

    let request = CompletionRequest {
        provider: provider_kind,
        api_key: provider_key.api_key.as_str().to_owned(),
        base_url: provider_key.base_url.clone(),
        model: model_name.clone(),
        system_prompt,
        messages: chat_messages,
        tools,
        max_tokens: 4096,
    };

    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let bot_id = bot.id;

    let stream_fut = async {
        let result = llm
            .stream_completion(&request, |chunk| {
                let _ = tx.send(chunk.to_owned());
            })
            .await;
        drop(tx);
        result
    };

    let broadcast_fut = async {
        let mut pending = String::new();
        let mut ticker = tokio::time::interval(Duration::from_millis(40));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                maybe_chunk = rx.recv() => {
                    match maybe_chunk {
                        Some(chunk) => {
                            pending.push_str(&chunk);
                            if pending.len() >= 64 {
                                flush_delta(thread_id, bot_id, &mut pending).await;
                            }
                        }
                        None => {
                            flush_delta(thread_id, bot_id, &mut pending).await;
                            break;
                        }
                    }
                }
                _ = ticker.tick() => {
                    flush_delta(thread_id, bot_id, &mut pending).await;
                }
            }
        }
    };

    let (completion_result, ()) = tokio::join!(stream_fut, broadcast_fut);

    match completion_result {
        Ok(result) => {
            let tool_calls_json = if result.tool_calls.is_empty() {
                None
            } else {
                Some(serde_json::to_string(&result.tool_calls)?)
            };

            let saved = create!(Message {
                thread_id: thread.id,
                role: MessageRole::Assistant,
                content_md: result.content,
                provider: Some(provider_kind.as_str().to_owned()),
                model: Some(model_name),
                input_tokens: result.input_tokens,
                cached_tokens: result.cached_tokens,
                output_tokens: result.output_tokens,
                cost_usd_micros: result.cost_usd_micros,
                error_text: None::<String>,
                tool_calls_json,
                tool_call_id: None::<String>,
            })
            .await?;

            if !result.tool_calls.is_empty() {
                update!(thread {
                    last_message_at: Some(laravel::now()),
                })
                .await?;

                return Ok(LlmTurnStep::ToolCalls {
                    bot_id: bot.id,
                    calls: result.tool_calls,
                });
            }

            let has_steering_followup = Message::query()
                .filter(
                    Message::thread_id.eq(thread.id)
                        & Message::role.eq(MessageRole::User)
                        & Message::id.gt(last_seen_message_id),
                )
                .exists()
                .await?;

            update!(thread {
                status: if has_steering_followup {
                    ThreadStatus::Running
                } else {
                    ThreadStatus::Idle
                },
                last_message_at: Some(laravel::now()),
            })
            .await?;

            ThreadCompleted {
                thread_id: thread.id,
                bot_id: bot.id,
                message_id: saved.id,
                input_tokens: saved.input_tokens,
                cached_tokens: saved.cached_tokens,
                output_tokens: saved.output_tokens,
                cost_usd_micros: saved.cost_usd_micros,
            }
            .dispatch()
            .await?;

            if has_steering_followup {
                return Ok(LlmTurnStep::Steered);
            }

            Ok(LlmTurnStep::Completed { message_id: saved.id })
        }
        Err(error) => {
            record_failure(
                &mut thread,
                &bot,
                provider_kind.as_str(),
                &model_name,
                error.to_string(),
            )
            .await?;
            Ok(LlmTurnStep::Failed)
        }
    }
}

async fn collect_visible_tools(
    bot: &Bot,
    mcp: &McpManager,
) -> laravel::Result<Vec<crate::agent::tools::ToolDefinition>> {
    let mut definitions = builtin_tool_definitions(&bot.enabled_builtins());

    let grants = BotMcpGrant::query()
        .filter(BotMcpGrant::bot_id.eq(bot.id))
        .get()
        .await?;

    if grants.is_empty() {
        return Ok(definitions);
    }

    let instances = McpInstance::query().filter(McpInstance::enabled.eq(true)).get().await?;

    let overrides = ToolPolicy::query().filter(ToolPolicy::bot_id.eq(bot.id)).get().await?;

    definitions.retain(|tool| {
        evaluate_tool_policy(bot, &tool.name, &grants, &instances, &overrides) != ToolPolicyLevel::Block
    });

    for grant in &grants {
        let Some(instance) = instances.iter().find(|item| item.id == grant.mcp_instance_id) else {
            continue;
        };

        match mcp.discover_tools(instance).await {
            Ok(tools) => {
                for tool in tools {
                    if evaluate_tool_policy(bot, &tool.name, &grants, &instances, &overrides) != ToolPolicyLevel::Block
                    {
                        definitions.push(tool);
                    }
                }
            }
            Err(error) => {
                tracing::warn!(%error, instance = %instance.name, "failed to discover MCP tools");
            }
        }
    }

    Ok(definitions)
}

async fn evaluate_policy_for_bot(bot_id: i64, tool_name: &str) -> laravel::Result<ToolPolicyLevel> {
    let bot = Bot::find_or_fail(bot_id).await?;
    let grants = BotMcpGrant::query()
        .filter(BotMcpGrant::bot_id.eq(bot_id))
        .get()
        .await?;
    let instances = McpInstance::query().filter(McpInstance::enabled.eq(true)).get().await?;
    let overrides = ToolPolicy::query().filter(ToolPolicy::bot_id.eq(bot_id)).get().await?;

    Ok(evaluate_tool_policy(&bot, tool_name, &grants, &instances, &overrides))
}

async fn run_authorized_tool(
    bot_id: i64,
    qualified_name: &str,
    arguments: &serde_json::Value,
    memory: &MemoryStore,
    mcp: &McpManager,
) -> laravel::Result<String> {
    let bot = Bot::find_or_fail(bot_id).await?;

    if is_builtin_tool(qualified_name) {
        if !bot.enabled_builtins().iter().any(|name| name == qualified_name) {
            return Ok(format!("Built-in tool '{qualified_name}' is disabled for this bot."));
        }

        return match execute_builtin_tool(memory, &bot.slug, &bot.name, qualified_name, arguments).await {
            Ok(output) => Ok(output),
            Err(error) => Ok(format!("Tool error: {error}")),
        };
    }

    let Some((instance_name, raw_tool_name)) = parse_mcp_tool_name(qualified_name) else {
        return Ok(format!("Unknown tool '{qualified_name}'."));
    };

    let Some(instance) = McpInstance::query()
        .filter(McpInstance::name.eq(instance_name) & McpInstance::enabled.eq(true))
        .first()
        .await?
    else {
        return Ok(format!("MCP instance '{instance_name}' is not available."));
    };

    let granted = BotMcpGrant::query()
        .filter(BotMcpGrant::bot_id.eq(bot_id) & BotMcpGrant::mcp_instance_id.eq(instance.id))
        .exists()
        .await?;

    if !granted {
        return Ok(format!(
            "Bot '{}' does not have access to MCP instance '{instance_name}'.",
            bot.slug
        ));
    }

    match mcp.call_tool(&instance, raw_tool_name, arguments.clone()).await {
        Ok(output) => Ok(output),
        Err(error) => Ok(format!("MCP tool error: {error}")),
    }
}

async fn save_tool_message(
    thread_id: i64,
    bot_id: i64,
    tool_call_id: &str,
    tool_name: &str,
    output: String,
) -> laravel::Result<()> {
    create!(Message {
        thread_id,
        role: MessageRole::Tool,
        content_md: output,
        provider: None::<String>,
        model: Some(tool_name.to_owned()),
        input_tokens: 0,
        cached_tokens: 0,
        output_tokens: 0,
        cost_usd_micros: 0,
        error_text: None::<String>,
        tool_calls_json: None::<String>,
        tool_call_id: Some(tool_call_id.to_owned()),
    })
    .await?;

    ThreadToolCompleted {
        thread_id,
        bot_id,
        tool_name: tool_name.to_owned(),
    }
    .dispatch()
    .await?;

    Ok(())
}

async fn flush_delta(thread_id: i64, bot_id: i64, pending: &mut String) {
    if pending.is_empty() {
        return;
    }

    let delta = std::mem::take(pending);
    if let Err(error) = (ThreadDelta {
        thread_id,
        bot_id,
        delta,
    })
    .dispatch()
    .await
    {
        tracing::warn!(%error, thread_id, "failed to broadcast thread delta");
    }
}

async fn record_failure(
    thread: &mut Thread,
    bot: &Bot,
    provider: &str,
    model: &str,
    error: String,
) -> laravel::Result<()> {
    create!(Message {
        thread_id: thread.id,
        role: MessageRole::Assistant,
        content_md: String::new(),
        provider: Some(provider.to_owned()),
        model: Some(model.to_owned()),
        input_tokens: 0,
        cached_tokens: 0,
        output_tokens: 0,
        cost_usd_micros: 0,
        error_text: Some(error.clone()),
        tool_calls_json: None::<String>,
        tool_call_id: None::<String>,
    })
    .await?;

    update!(thread {
        status: ThreadStatus::Failed,
        last_message_at: Some(laravel::now()),
    })
    .await?;

    ThreadFailed {
        thread_id: thread.id,
        bot_id: bot.id,
        error,
    }
    .dispatch()
    .await?;

    Ok(())
}
