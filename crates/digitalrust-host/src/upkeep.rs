//! Work a host does on a timer rather than for a request.

use digitalrust_core::clock::now_ms;
use digitalrust_core::graph::Deleted;
use digitalrust_runtime::dispatcher::Dispatcher;
use digitalrust_runtime::persistence::Outbox;
use std::time::Duration;

/// Erases what was deleted too long ago to be undone ([`Dispatcher::erase_deleted`]), now and every
/// `period` after, for as long as it is polled; a day is often enough. What went is handed to
/// `erased`, which deletes the files it leads to, if any. A storage failure is passed to `warn`
/// and tried again at the next tick.
pub async fn erase_every<S: Outbox>(
    dispatcher: &Dispatcher<S>,
    period: Duration,
    erased: impl Fn(Vec<Deleted>),
    warn: impl Fn(&str),
) {
    let mut ticks = tokio::time::interval(period);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        match dispatcher.erase_deleted(now_ms()).await {
            Ok(gone) if gone.is_empty() => {}
            Ok(gone) => erased(gone),
            Err(e) => warn(&format!("what was deleted could not be erased: {e:?}")),
        }
    }
}
