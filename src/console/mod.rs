pub mod vapid_keys;

use laravel::schedule::{self, Schedule};

use crate::agent::routines::dispatch_due_routines;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule
        .call(run_due_routines)
        .name("pulse:dispatch-routines")
        .every_minute()
        .without_overlapping();
    schedule.command("workflow:recover").every_five_minutes();
    schedule.command("workflow:prune").daily();
}

async fn run_due_routines() -> laravel::Result<()> {
    let count = dispatch_due_routines().await?;
    if count > 0 {
        tracing::info!(dispatched = count, "Dispatched due routines");
    }
    Ok(())
}
