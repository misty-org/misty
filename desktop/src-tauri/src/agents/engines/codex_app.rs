//! What is left of the old Codex app-server transport: the denials the slash commands list, and the
//! `initialize` parameters of the out-of-turn app-server calls (`codex_rpc.rs`). Turns run on the engine layer (`codex_core.rs`).

use serde_json::{json, Value};

#[path = "codex_app_denials.rs"]
pub(super) mod denials;

pub(super) fn initialize_params(experimental: bool) -> Value {
    json!({
        "clientInfo": { "name": "codex-backend", "version": "" },
        "capabilities": { "experimentalApi": experimental },
    })
}
