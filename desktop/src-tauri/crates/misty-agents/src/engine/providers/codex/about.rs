//! What Codex answers about itself.

use crate::engine::capabilities::Capabilities;
use crate::engine::harness::{Provider, Trust};
use crate::engine::modes::{MistyMode, NativeMode};

pub struct Codex;

impl Provider for Codex {
    fn id(&self) -> &'static str {
        "codex"
    }
    fn name(&self) -> &'static str {
        "Codex"
    }
    fn binary(&self) -> &'static str {
        "codex"
    }
    fn args(&self) -> &'static [&'static str] {
        &["app-server"]
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            emits_proposed_plan: true,
            reports_cost: false,
            counts_during_turn: true,
        }
    }
    fn compacts(&self) -> bool {
        true
    }
    fn usual_context(&self) -> u64 {
        256_000
    }
    fn trust(&self, _listed: &[String]) -> Trust {
        Trust::EVERY
    }
    fn native_mode(&self, mode: MistyMode, _listed: &[String]) -> Option<NativeMode> {
        let (approval, sandbox) = match mode {
            MistyMode::Supervised => ("untrusted", "read-only"),
            MistyMode::AcceptEdits | MistyMode::Plan => ("untrusted", "workspace-write"),
            MistyMode::Auto => ("on-request", "workspace-write"),
            MistyMode::FullAccess => ("never", "workspace-write"),
        };
        Some(NativeMode::Codex {
            approval_policy: approval.to_owned(),
            sandbox: sandbox.to_owned(),
            plan: mode == MistyMode::Plan,
        })
    }
}
