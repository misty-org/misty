//! Crush.

use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::consent::Setting;

pub struct Crush;

impl Agent for Crush {
    fn id(&self) -> &'static str {
        "crush"
    }
    fn name(&self) -> &'static str {
        "Crush"
    }
    fn setting(&self) -> Option<Setting> {
        Some(Setting::mode("normal", None, "yolo"))
    }
}
