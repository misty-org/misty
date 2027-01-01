//! Ante.

use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::consent::Setting;

pub struct Ante;

impl Agent for Ante {
    fn id(&self) -> &'static str {
        "ante"
    }
    fn name(&self) -> &'static str {
        "Ante"
    }
    fn binary(&self) -> &'static str {
        "ante-acp"
    }
    fn args(&self) -> &'static [&'static str] {
        &[]
    }
    // It starts by judging for itself.
    fn setting(&self) -> Option<Setting> {
        Some(Setting::mode("strict", None, "yolo"))
    }
}
