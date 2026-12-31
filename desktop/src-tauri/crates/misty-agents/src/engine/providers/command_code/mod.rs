//! Command Code.

use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::consent::Setting;

pub struct CommandCode;

impl Agent for CommandCode {
    fn id(&self) -> &'static str {
        "command-code"
    }
    fn name(&self) -> &'static str {
        "Command Code"
    }
    fn setting(&self) -> Option<Setting> {
        Some(Setting::mode("default", None, "bypass"))
    }
}
