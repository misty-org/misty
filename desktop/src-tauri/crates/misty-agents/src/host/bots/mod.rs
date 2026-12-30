//! Bots: their cards, jobs, computers and the agents they start.

pub(in crate::host) mod bot_asks;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "bot_card verifies signed Bot cards and updates SQLite watermarks in the host's data store"
)]
pub mod bot_card;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "bot_change inspects and pushes isolated per-job clean copies under the host's session directory"
)]
pub(in crate::host) mod bot_change;
pub mod bot_exchanges;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "reads Misty's shared extensions snapshot and stages per-Bot isolated skill files"
)]
pub(crate) mod bot_extensions;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "finds out where a chat's own folders really are, to compare them with the one it asked for"
)]
pub(in crate::host) mod bot_helpers;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "bot_jobs creates and sweeps isolated per-job scratch folders under the host's session directory"
)]
pub mod bot_jobs;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "bot_machine keeps the Bots' own computers in Misty's folder and finds the programs that came with Misty"
)]
pub(in crate::host) mod bot_machine;
pub(in crate::host) mod bot_powers;
pub(in crate::host) mod bot_proof;
pub(in crate::host) mod bot_screen;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "bot_turns keeps pending Bot turns inside the host's own session folder"
)]
pub(in crate::host) mod bot_turns;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "bot_worker keeps each Bot's folder in the host's session folder"
)]
pub(in crate::host) mod bot_worker;
pub(crate) mod cron;
pub(in crate::host) mod job_lease;
#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "proving job tests build practice git repos and check real OS command lock containment"
)]
pub(in crate::host) mod proving_jobs_tests;
