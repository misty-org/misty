//! Autohand Code.

use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::consent::Setting;

pub struct Autohand;

impl Agent for Autohand {
    fn id(&self) -> &'static str {
        "autohand"
    }
    fn name(&self) -> &'static str {
        "Autohand Code"
    }
    fn args(&self) -> &'static [&'static str] {
        &["--acp"]
    }
    fn setting(&self) -> Option<Setting> {
        Some(Setting::mode("default", None, "yolo"))
    }
}
