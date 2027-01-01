//! What the engine layer needs from the app around it, reduced to what Misty keeps: its tables in
//! misty.db, its event sink, its few settings, and the paths it stages files in.

pub mod db;
pub mod event_sink;
pub mod mcp;
pub mod paths;
pub mod settings;

pub(crate) use misty_agents::starts::config::engine_support::{config, open_app, provider_files};
