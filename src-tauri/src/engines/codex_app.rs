// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong), src-tauri/src/engine/codex_app.rs.
//! What is left of the old Codex app-server transport: the denials the slash commands list, the
//! permission profile a Codex run's thread config carries, and the `initialize` parameters of the
//! out-of-turn app-server calls (`codex_rpc.rs`). Turns run on the engine layer (`codex_core.rs`).

use serde_json::{json, Value};

use super::codex_read_only;
use super::SendRequest;

#[path = "codex_app_denials.rs"]
pub(super) mod denials;
#[path = "codex_app_sandbox.rs"]
pub(super) mod sandbox;

pub(super) fn initialize_params(experimental: bool) -> Value {
    json!({
        "clientInfo": { "name": "codex-backend", "version": "" },
        "capabilities": { "experimentalApi": experimental },
    })
}
