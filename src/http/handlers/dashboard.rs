use laravel::inertia::{self, Page, props};
use laravel::task;

use crate::models::{Approval, Bot};

pub async fn index() -> laravel::Result<Page> {
    let (bots, approvals) = task::try_join!(
        Bot::query().order_by(Bot::id.asc()).get(),
        Approval::query()
            .with(Approval::bot)
            .order_by(Approval::id.desc())
            .limit(25)
            .get(),
    )?;

    Ok(inertia::render("Dashboard", props! { bots, approvals }))
}
