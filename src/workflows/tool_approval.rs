use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::queue::Queueable;
use laravel::time::Timestamp;
use laravel::workflow::{Run, RunId, Token, workflow};
use serde::{Deserialize, Serialize};

use crate::agent::policy::upsert_tool_policy;
use crate::events::{ApprovalRequested, ApprovalResolved};
use crate::models::{Approval, ApprovalStatus, ToolPolicyLevel};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    Approved,
    AlwaysAllow,
    Denied,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolApprovalOutcome {
    pub approval_id: i64,
    pub status: ApprovalStatus,
}

pub fn approval_decision_token(run_id: RunId) -> Token<ApprovalDecision> {
    Token::new(format!("pulse.approval.{run_id}"))
}

#[derive(Queueable)]
pub struct ToolApprovalWorkflow {
    pub bot_id: i64,
    pub tool_name: String,
    pub tool_args_json: String,
}

#[workflow(name = "pulse.tool_approval")]
impl ToolApprovalWorkflow {
    async fn handle(self, run: &Run) -> laravel::Result<ToolApprovalOutcome> {
        let token = approval_decision_token(run.id());
        let token_string = format!("pulse.approval.{}", run.id());
        let run_id = run.id().to_string();

        let approval_id = run
            .step("record approval request", async {
                let approval = create!(Approval {
                    bot_id: self.bot_id,
                    thread_id: None::<i64>,
                    workflow_run_id: run_id.clone(),
                    resume_token: token_string.clone(),
                    tool_name: self.tool_name.clone(),
                    tool_args_json: self.tool_args_json.clone(),
                    status: ApprovalStatus::Pending,
                    decided_at: None::<Timestamp>,
                })
                .await?;

                ApprovalRequested {
                    approval_id: approval.id,
                    bot_id: approval.bot_id,
                    thread_id: approval.thread_id,
                    tool_name: approval.tool_name.clone(),
                    tool_args_json: approval.tool_args_json.clone(),
                }
                .dispatch()
                .await?;

                Ok(approval.id)
            })
            .await?;

        let decision = run.wait_for(token).await?;

        let final_status = match decision {
            ApprovalDecision::Approved | ApprovalDecision::AlwaysAllow => ApprovalStatus::Approved,
            ApprovalDecision::Denied => ApprovalStatus::Denied,
        };

        run.step("finalize approval", async {
            let mut approval = Approval::find_or_fail(approval_id).await?;

            update!(approval {
                status: final_status,
                decided_at: Some(laravel::now()),
            })
            .await?;

            if decision == ApprovalDecision::AlwaysAllow {
                upsert_tool_policy(approval.bot_id, &approval.tool_name, ToolPolicyLevel::Allow).await?;
            }

            ApprovalResolved {
                approval_id: approval.id,
                bot_id: approval.bot_id,
                thread_id: approval.thread_id,
                tool_name: approval.tool_name.clone(),
                status: final_status,
            }
            .dispatch()
            .await?;

            Ok(())
        })
        .await?;

        Ok(ToolApprovalOutcome {
            approval_id,
            status: final_status,
        })
    }
}
