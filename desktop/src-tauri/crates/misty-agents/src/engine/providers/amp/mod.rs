//! Amp. It speaks in lines of JSON instead of ACP.

use crate::engine::capabilities::{named_acp, Capabilities};
use crate::engine::harness::{Provider, Trust};
use crate::engine::modes::{MistyMode, NativeMode};

pub struct Amp;

impl Provider for Amp {
    fn id(&self) -> &'static str {
        "amp"
    }
    fn name(&self) -> &'static str {
        "Amp"
    }
    fn binary(&self) -> &'static str {
        "amp"
    }
    fn args(&self) -> &'static [&'static str] {
        &["--execute", "--stream-json"]
    }
    fn capabilities(&self) -> Capabilities {
        named_acp(false, false)
    }
    fn trust(&self, _listed: &[String]) -> Trust {
        Trust {
            auto: false,
            ..Trust::EVERY
        }
    }
    fn native_mode(&self, mode: MistyMode, _listed: &[String]) -> Option<NativeMode> {
        Some(NativeMode::Asking {
            asks: mode != MistyMode::FullAccess,
            value: None,
        })
    }
}
