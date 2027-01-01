//! What Muse answers about itself.

use crate::engine::capabilities::Capabilities;
use crate::engine::harness::{Provider, Trust};
use crate::engine::modes::{MistyMode, NativeMode};

pub struct Muse;

impl Provider for Muse {
    fn id(&self) -> &'static str {
        "muse"
    }
    fn name(&self) -> &'static str {
        "Muse"
    }
    fn binary(&self) -> &'static str {
        "muse"
    }
    fn args(&self) -> &'static [&'static str] {
        // Without the second one Muse asks about the folder in a terminal, which a chat doesn't have.
        &["serve", "--trust-workspace"]
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            emits_proposed_plan: false,
            reports_cost: true,
            counts_during_turn: true,
        }
    }
    fn compacts(&self) -> bool {
        true
    }
    fn usual_context(&self) -> u64 {
        1_000_000
    }
    fn trust(&self, _listed: &[String]) -> Trust {
        Trust::EVERY
    }
    fn native_mode(&self, mode: MistyMode, _listed: &[String]) -> Option<NativeMode> {
        let asks = if mode == MistyMode::FullAccess {
            super::launch::UNASKED
        } else {
            super::launch::ASKING
        };
        Some(NativeMode::Asking {
            asks: mode != MistyMode::FullAccess,
            value: Some(asks.profile.to_owned()),
        })
    }
}
