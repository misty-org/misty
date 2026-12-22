#![allow(
    clippy::too_many_arguments,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "The terminal host modules and re-exports serve the host runtime, and only touch the host's own data folder and the processes it starts, never a path an agent or the person named"
)]

pub(crate) mod agent_resume;
pub(crate) mod background_agent;
pub(crate) mod detect;
#[cfg(unix)]
pub(crate) mod handoff;
pub(crate) mod ipc;
pub(crate) mod logging;
pub(crate) mod noninteractive_process;
pub(crate) mod osc;
pub(crate) mod persist;
pub(crate) mod platform;
pub(crate) mod session;
pub(crate) mod shutdown;
pub(crate) mod socket_paths;
pub(crate) mod sound;
pub(crate) mod state;
pub(crate) mod thread_spawn;
pub(crate) mod title;
pub(crate) mod workspace;
pub(crate) mod workspace_git;
pub(crate) mod worktree;
