//! MiniMax Code.

use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::consent::Setting;

pub struct MiniMaxCode;

impl Agent for MiniMaxCode {
    fn id(&self) -> &'static str {
        "minimax-code"
    }
    fn name(&self) -> &'static str {
        "MiniMax Code"
    }
    fn binary(&self) -> &'static str {
        "mcode"
    }
    fn does_unasked(&self) -> Option<&'static str> {
        Some("edits files in its folder")
    }
    // It starts by judging for itself.
    fn setting(&self) -> Option<Setting> {
        Some(Setting {
            id: "permissionMode",
            ..Setting::mode("default", Some("auto"), "bypassPermissions")
        })
    }
}
