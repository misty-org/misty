//! The other direction: this computer asking for files on one of the person's other computers
//! (`ask.rs`), copying between any two of them (`between.rs`), fetching a file to look at
//! (`fetch.rs`), undoing what was changed there (`undo.rs`) and letting agents ask (`for_agents.rs`).
//! A request names one computer and is never tried on another; that computer checks its own access.
pub(crate) mod ask;
pub(crate) mod between;
pub(crate) mod fetch;
pub(crate) mod for_agents;
mod paths;
pub(crate) mod undo;

#[cfg(all(test, unix))]
mod between_tests;
#[cfg(test)]
mod tests;

use std::time::Duration;

use tokio::runtime::Handle;

/// For work that already has a thread of its own, such as an undo or a job.
fn wait<T>(work: impl std::future::Future<Output = T>) -> T {
    Handle::current().block_on(work)
}

async fn within<T>(limit: Duration, work: impl std::future::Future<Output = T>) -> Option<T> {
    tokio::time::timeout(limit, work).await.ok()
}
