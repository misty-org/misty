//! MiMo Code, built on OpenCode.

use crate::engine::providers::acp::agent::set;
use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::agent::Env;
use crate::engine::providers::opencode::{self, config};

pub struct MimoCode;

impl Agent for MimoCode {
    fn id(&self) -> &'static str {
        "mimo-code"
    }
    fn name(&self) -> &'static str {
        "MiMo Code"
    }
    fn binary(&self) -> &'static str {
        "mimo"
    }
    opencode::ways!();
    fn asking_env(&self, asks: bool, env: &mut Env) {
        set(env, "MIMOCODE_ENABLE_QUESTION_TOOL", "true");
        config::ask(env, "MIMOCODE", config::rules("build"), asks);
    }
}
