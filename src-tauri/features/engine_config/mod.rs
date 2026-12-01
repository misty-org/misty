// Settings › Engines: what Misty manages of the agent engines themselves, on this computer only.
// Each engine's own MCP servers, a skills hub, a prompt library, plan limits and usage, installing
// and updating the CLIs, provider channels, the network proxy, fonts and a performance panel.
//
// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.

#![cfg_attr(test, allow(clippy::disallowed_methods, clippy::disallowed_types))]

pub mod engine_channels;
pub mod engine_support;
pub mod host;
pub mod known_names;
pub mod support;

pub mod cc_switch;
pub mod channels;
pub mod cli_lifecycle;
pub mod engine_env;
pub mod fonts;
pub mod marketplace;
pub mod mcp;
pub mod metrics;
pub mod prompts;
pub mod provider_files;
pub mod provider_models;
pub mod proxy;
pub mod skills_hub;
pub mod usage_limits;
pub mod usage_stats;

pub fn setup(app: &tauri::AppHandle) {
    support::set_app(app);
    support::allow_engine_config_locations();
    skills_hub::allow_skill_targets();
    skills_hub::repoint_skill_links();
    metrics::init();
}

pub fn shutdown() {
    metrics::shutdown();
}

#[cfg(test)]
#[ctor::ctor]
fn isolate_tests() {
    file_access::paths::isolate_for_tests();
}
