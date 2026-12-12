#![allow(
    dead_code,
    unused_imports,
    clippy::too_many_arguments,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "Herdr's copied code: much of it, and the re-exports that name it, serve later parts of the host, and it only touches the host's own data folder and the processes it starts, never a path an agent or the person named"
)]

pub(crate) mod agent_detection;
pub(crate) mod agent_resume;
pub(crate) mod background_agent;
pub(crate) mod checksum;
pub(crate) mod config;
pub(crate) mod detect;
pub(crate) mod ipc;
pub(crate) mod logging;
pub(crate) mod metadata_tokens;
pub(crate) mod noninteractive_process;
pub(crate) mod persist;
pub(crate) mod platform;
pub(crate) mod session;
pub(crate) mod shutdown;
pub(crate) mod socket_paths;
pub(crate) mod thread_spawn;
pub(crate) use ghostty_vt as ghostty;
#[cfg(unix)]
pub(crate) mod handoff;
pub(crate) mod handoff_runtime;
pub(crate) mod layout;
pub(crate) mod osc;
pub(crate) mod pane;
pub(crate) mod pty;
pub(crate) mod sound;
pub(crate) mod terminal;
pub(crate) mod terminal_theme;
pub(crate) mod workspace;
pub(crate) mod workspace_git;
pub(crate) mod worktree;

pub(crate) const MISTY_HOST_ENV_VAR: &str = "MISTY_HOST";
pub(crate) const MISTY_HOST_ENV_VALUE: &str = "1";
