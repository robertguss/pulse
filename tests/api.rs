use app::models::{Approval, ApprovalStatus, Bot};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn api_health_reports_database_counts(app: Application) -> laravel::Result<()> {
    let bot = Bot::factory().create().await?;

    create!(Approval::factory() {
        bot_id: bot.id,
        status: ApprovalStatus::Pending,
    })
    .await?;

    create!(Approval::factory() {
        bot_id: bot.id,
        status: ApprovalStatus::Approved,
    })
    .await?;

    app.get("/api/v1/health").await.assert_ok().assert_json(json!({
        "app": "pulse",
        "laravel": laravel::VERSION,
        "bots": 1,
        "pending_approvals": 1,
    }));

    Ok(())
}
