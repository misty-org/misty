//! What the engine layer needs from the app around it, reduced to what Misty keeps: its tables in
//! misty.db, its event sink, its few settings, and the paths it stages files in.

pub mod config;
pub mod db;
pub mod event_sink;
pub mod files;
pub mod mcp;
pub mod open_app;
pub mod paths;
pub mod provider_files;
pub mod settings;
