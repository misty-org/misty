//! Folders, Git and shared workspaces on this computer.

#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "code_work prepares isolated local git clones and runs locked commands inside per-job scratch directories"
)]
pub mod code_work;
pub(in crate::host) mod forge_cli;
pub(in crate::host) mod forge_more;
pub(in crate::host) mod git;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "copies between the folders of one job, in the host's own session folder"
)]
pub(in crate::host) mod job_copy;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "finds out where a run's own folders really are; what is in them opens through the files gate"
)]
pub(in crate::host) mod open_files;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "tests build their fixtures in their own temporary folders"
)]
pub(in crate::host) mod project_bridge;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "project_folders canonicalizes and checks the owner's configured authorized roots"
)]
pub(in crate::host) mod project_folders;
