//! Misty's AI, agent engine, tools, recall, workflows, and `misty-agents` host crate.
//!
//! `misty-desktop` depends on this crate with `default-features = false` (only `engine`,
//! `tools`, `recall`, and `documents` — no Zig/Ghostty VT, no QuickJS, no host daemon).
//! The `misty-agents` binary enables the `daemon` feature (the default).

pub mod documents;
pub mod engine;
pub mod permits;
pub mod recall;
pub mod starts;
pub mod tools;

#[cfg(feature = "daemon")]
pub mod host;
#[cfg(feature = "daemon")]
pub mod vt;
#[cfg(feature = "daemon")]
pub mod workflows;
