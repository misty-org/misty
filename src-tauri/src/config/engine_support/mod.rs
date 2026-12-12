//! What desktop-cc-gui's engine layer needs from the app around it, reduced to what Misty keeps:
//! its tables in misty.db, its event sink, its few settings, and the paths it stages files in.
//! Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong); each file names its
//! source.

pub mod config;
pub mod db;
pub mod event_sink;
pub mod files;
pub mod mcp;
pub mod open_app;
pub mod paths;
pub mod provider_files;
pub mod settings;
