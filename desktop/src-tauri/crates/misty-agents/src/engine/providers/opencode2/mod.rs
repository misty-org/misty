//! OpenCode's second version.

use crate::engine::providers::acp::agent::set;
use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::agent::Env;
use crate::engine::providers::opencode::{self, config};

pub struct OpenCode2;

impl Agent for OpenCode2 {
    fn id(&self) -> &'static str {
        "opencode2"
    }
    fn name(&self) -> &'static str {
        "OpenCode 2"
    }
    opencode::ways!();
    fn asking_env(&self, asks: bool, env: &mut Env) {
        set(env, "OPENCODE_CLIENT", "acp");
        set(env, "OPENCODE_ENABLE_QUESTION_TOOL", "true");
        config::ask(env, "OPENCODE", config::ordered_rules("build"), asks);
    }
    fn speaks_by_itself(&self) -> bool {
        true
    }
    fn wakes_after_commands(&self) -> bool {
        true
    }
}
