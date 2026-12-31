//! Qoder CLI.

use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::consent::Setting;

pub struct Qoder;

impl Agent for Qoder {
    fn id(&self) -> &'static str {
        "qoder"
    }
    fn name(&self) -> &'static str {
        "Qoder CLI"
    }
    fn binary(&self) -> &'static str {
        "qodercli"
    }
    fn args(&self) -> &'static [&'static str] {
        &["--acp"]
    }
    fn setting(&self) -> Option<Setting> {
        Some(Setting::mode("default", Some("auto"), "yolo"))
    }
}
