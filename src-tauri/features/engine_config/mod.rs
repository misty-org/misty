// Settings › Agents: what Misty manages of the agent engines themselves, on this computer only.
// Each engine's own MCP servers, a prompt library, plan limits, installing
// and updating the CLIs, provider channels, and the network proxy.
//
// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.

#![cfg_attr(test, allow(clippy::disallowed_methods, clippy::disallowed_types))]

pub mod engine_channels;
pub mod engine_support;
pub mod host;
pub mod known_names;
pub mod support;

pub mod channels;
pub mod cli_lifecycle;
pub mod engine_runs;
pub mod mcp;
pub mod prompts;
pub mod provider_files;
pub mod provider_models;
pub mod proxy;
pub mod usage_limits;

pub fn setup(app: &tauri::AppHandle) {
    support::set_app(app);
    support::allow_engine_config_locations();
}

#[cfg(test)]
#[ctor::ctor]
fn isolate_tests() {
    file_access::paths::isolate_for_tests();
}
