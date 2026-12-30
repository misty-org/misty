//! Runs of agents: how they start, go on, wait and end.

#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "decides which folders are open from their real paths and the owner's own settings"
)]
pub(in crate::host) mod agent_models;
pub(in crate::host) mod agent_runs;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "asks whether a chat's folder is still there"
)]
pub(in crate::host) mod chat_turns;
pub(in crate::host) mod engines;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the run journal lives in the host's own session folder (runs/<run>)"
)]
pub(in crate::host) mod journal;
pub(in crate::host) mod outbox;
pub(in crate::host) mod processes;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "provider_probe inspects local CLI installation and read-only auth state on the host"
)]
pub mod provider_probe;
pub(in crate::host) mod run_family;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a run's PATH shim and the runs it lists are the host's own files in its session folder"
)]
pub(in crate::host) mod run_table;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "wakes persists durable wake events, family stops, and parent links in the host's SQLite store"
)]
pub mod wakes;
