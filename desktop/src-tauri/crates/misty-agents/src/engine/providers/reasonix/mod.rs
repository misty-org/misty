//! Reasonix.

use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::consent::Setting;

pub struct Reasonix;

impl Agent for Reasonix {
    fn id(&self) -> &'static str {
        "reasonix"
    }
    fn name(&self) -> &'static str {
        "Reasonix"
    }
    fn setting(&self) -> Option<Setting> {
        Some(Setting::mode("default", None, "bypass"))
    }
}
