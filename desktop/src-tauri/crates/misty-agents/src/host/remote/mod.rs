//! The owner's other devices and the server: who may reach this computer, and what they ask of it.

pub(in crate::host) mod app_calls;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "device_trust stores sealed device trust state and SQLite revocation blocklist in the host's session folder"
)]
pub mod device_trust;
#[allow(
    clippy::disallowed_methods,
    reason = "the host resolves its own program and the folder Misty's programs run from"
)]
pub(in crate::host) mod peer;
pub(in crate::host) mod realtime;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "remote control keeps its audit log and pinned keys in the host's own session folder and reads authorized agent folders"
)]
pub(in crate::host) mod remote_control;
#[cfg_attr(
    test,
    allow(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "tests build their fixtures in their own temporary folders"
    )
)]
pub(in crate::host) mod ssh_projects;
