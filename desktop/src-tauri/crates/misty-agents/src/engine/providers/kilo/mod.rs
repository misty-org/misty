//! Kilocode, built on OpenCode.

use crate::engine::providers::acp::agent::set;
use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::agent::Env;
use crate::engine::providers::opencode::{self, config};

pub struct Kilo;

impl Agent for Kilo {
    fn id(&self) -> &'static str {
        "kilo"
    }
    fn name(&self) -> &'static str {
        "Kilocode"
    }
    opencode::ways!();
    fn asking_env(&self, asks: bool, env: &mut Env) {
        set(env, "KILO_ENABLE_QUESTION_TOOL", "true");
        config::ask(env, "KILO", config::rules("code"), asks);
    }
}
