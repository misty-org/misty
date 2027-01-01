//! What Claude Code answers about itself.

use crate::engine::capabilities::Capabilities;
use crate::engine::harness::{Provider, Trust};
use crate::engine::modes::{claude_supervised_value, MistyMode, NativeMode};

pub struct Claude;

impl Provider for Claude {
    fn id(&self) -> &'static str {
        "claude"
    }
    fn name(&self) -> &'static str {
        "Claude Code"
    }
    fn binary(&self) -> &'static str {
        "claude"
    }
    fn args(&self) -> &'static [&'static str] {
        &[]
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            emits_proposed_plan: true,
            reports_cost: true,
            counts_during_turn: true,
        }
    }
    fn compacts(&self) -> bool {
        true
    }
    fn usual_context(&self) -> u64 {
        200_000
    }
    fn trust(&self, _listed: &[String]) -> Trust {
        Trust::EVERY
    }
    fn native_mode(&self, mode: MistyMode, listed: &[String]) -> Option<NativeMode> {
        let permission_mode = match mode {
            MistyMode::Supervised => claude_supervised_value(listed),
            MistyMode::AcceptEdits => "acceptEdits",
            MistyMode::Auto => "auto",
            MistyMode::Plan => "plan",
            MistyMode::FullAccess => "bypassPermissions",
        };
        Some(NativeMode::Claude {
            permission_mode: permission_mode.to_owned(),
            skip_permissions: mode == MistyMode::FullAccess,
        })
    }
}
