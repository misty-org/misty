//! Misty's shared non-AI platform core.
//!
//! Modules are feature-gated so thin targets (`misty-cef-helper`, mobile `packages/session`)
//! only compile the slices they need, while `misty-agents` and `misty-desktop` enable `full`
//! (and `sources` / `tauri` for the desktop shell).

pub mod clock;
pub mod safety;
pub mod text;

#[cfg(feature = "auth")]
pub mod auth;
#[cfg(feature = "full")]
pub mod documents;
#[cfg(feature = "full")]
pub mod files;
#[cfg(feature = "full")]
pub mod jobs;
#[cfg(feature = "link-preview")]
pub mod link_preview;
#[cfg(feature = "full")]
pub mod project;
#[cfg(feature = "full")]
pub mod protocol;
#[cfg(feature = "full")]
pub mod pty;
#[cfg(feature = "full")]
pub mod run_env;
#[cfg(feature = "full")]
pub mod shell;
#[cfg(feature = "sources")]
pub mod sources;
#[cfg(feature = "full")]
pub mod storage;
#[cfg(feature = "full")]
pub mod thread_folder;
