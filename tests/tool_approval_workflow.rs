use app::events::{ApprovalRequested, ApprovalResolved};
use app::models::{Approval, ApprovalStatus, Bot};
use app::workflows::{ApprovalDecision, ToolApprovalOutcome, ToolApprovalWorkflow, approval_decision_token};
use laravel::testing::prelude::*;
use laravel::{broadcast, workflow};

#[laravel::test]
async fn approval_workflow_pauses_and_completes_when_approved(app: Application) -> laravel::Result<()> {
    let bot = Bot::factory().create().await?;
    let broadcasts = broadcast::fake();

    let run = app
        .workflow(ToolApprovalWorkflow {
            bot_id: bot.id,
            tool_name: "slack.post_message".into(),
            tool_args_json: r##"{"channel":"#ops","text":"Deploy complete"}"##.into(),
        })
        .await;

    let token = approval_decision_token(run.id());
    run.assert_waiting_for(&token);

    let pending = Approval::query()
        .filter(Approval::workflow_run_id.eq(run.id().to_string()))
        .first()
        .await?
        .expect("pending approval row should exist");

    assert_eq!(pending.status, ApprovalStatus::Pending);
    assert!(pending.decided_at.is_none());

    broadcasts.assert_broadcasted_where::<ApprovalRequested>(|event| {
        event.channels == ["private-pulse.workspace"]
            && event.payload["approval_id"] == pending.id
            && event.payload["tool_name"] == "slack.post_message"
    });

    run.resume(token, ApprovalDecision::Approved)
        .await
        .assert_step_ran("finalize approval")
        .assert_completed_with(&ToolApprovalOutcome {
            approval_id: pending.id,
            status: ApprovalStatus::Approved,
        });

    let updated = Approval::find_or_fail(pending.id).await?;
    assert_eq!(updated.status, ApprovalStatus::Approved);
    assert!(updated.decided_at.is_some());

    broadcasts.assert_broadcasted_where::<ApprovalResolved>(|event| {
        event.channels == ["private-pulse.workspace"]
            && event.payload["approval_id"] == pending.id
            && event.payload["status"] == "approved"
    });

    Ok(())
}

#[laravel::test]
async fn approval_workflow_marks_denied_when_rejected(app: Application) -> laravel::Result<()> {
    let bot = Bot::factory().create().await?;
    let broadcasts = broadcast::fake();

    let run = app
        .workflow(ToolApprovalWorkflow {
            bot_id: bot.id,
            tool_name: "gmail.send".into(),
            tool_args_json: r##"{"to":"team@example.com"}"##.into(),
        })
        .await;

    let token = approval_decision_token(run.id());
    run.assert_waiting_for(&token);

    let pending = Approval::query()
        .filter(Approval::workflow_run_id.eq(run.id().to_string()))
        .first()
        .await?
        .expect("pending approval row should exist");

    run.resume(token, ApprovalDecision::Denied)
        .await
        .assert_completed_with(&ToolApprovalOutcome {
            approval_id: pending.id,
            status: ApprovalStatus::Denied,
        });

    let updated = Approval::find_or_fail(pending.id).await?;
    assert_eq!(updated.status, ApprovalStatus::Denied);
    assert!(updated.decided_at.is_some());

    broadcasts.assert_broadcasted_where::<ApprovalResolved>(|event| {
        event.channels == ["private-pulse.workspace"]
            && event.payload["approval_id"] == pending.id
            && event.payload["status"] == "denied"
    });

    Ok(())
}

#[laravel::test]
async fn posting_approval_starts_tool_approval_workflow(app: Application) -> laravel::Result<()> {
    let bot = Bot::factory().create().await?;
    let workflows = workflow::fake();

    app.post("/approvals")
        .form([
            ("bot_id", bot.id.to_string().as_str()),
            ("tool_name", "notion.update_page"),
            ("tool_args_json", r##"{"page_id":"abc"}"##),
        ])
        .await
        .assert_redirect_to("/");

    workflows.assert_started_where::<ToolApprovalWorkflow>(|run| {
        run.bot_id == bot.id && run.tool_name == "notion.update_page"
    });

    Ok(())
}

#[laravel::test]
async fn posting_approval_rejects_unknown_bot(app: Application) -> laravel::Result<()> {
    let workflows = workflow::fake();

    app.post("/approvals")
        .form([
            ("bot_id", "999999"),
            ("tool_name", "notion.update_page"),
            ("tool_args_json", "{}"),
        ])
        .await
        .assert_redirect()
        .assert_invalid(&["bot_id"]);

    workflows.assert_nothing_started();

    Ok(())
}

#[laravel::test]
async fn deciding_an_approval_over_http_resumes_waiting_workflow(app: Application) -> laravel::Result<()> {
    let bot = Bot::factory().create().await?;

    let run = app
        .workflow(ToolApprovalWorkflow {
            bot_id: bot.id,
            tool_name: "slack.post_message".into(),
            tool_args_json: "{}".into(),
        })
        .await;

    let pending = Approval::query()
        .filter(Approval::workflow_run_id.eq(run.id().to_string()))
        .first()
        .await?
        .expect("pending approval row should exist");

    app.post(format!("/approvals/{}/decision", pending.id))
        .form([("decision", "approved")])
        .await
        .assert_redirect_to("/")
        .assert_session_has("status", "Approval decision sent.");

    let decided = Approval::find_or_fail(pending.id).await?;
    assert_eq!(decided.status, ApprovalStatus::Approved);

    app.post(format!("/approvals/{}/decision", pending.id))
        .form([("decision", "denied")])
        .await
        .assert_redirect_to("/")
        .assert_session_has("status", "Approval was already decided.");

    Ok(())
}
