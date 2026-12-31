//! OpenRouter's models, through OpenCode.

use serde_json::json;

use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::agent::Env;
use crate::engine::providers::opencode::{self, config};

pub struct OpenRouter;

impl Agent for OpenRouter {
    fn id(&self) -> &'static str {
        "openrouter"
    }
    fn name(&self) -> &'static str {
        "OpenRouter"
    }
    fn binary(&self) -> &'static str {
        "opencode"
    }
    opencode::ways!();
    fn asking_env(&self, asks: bool, env: &mut Env) {
        let base = config::address(env, "OPENROUTER_BASE_URL", "https://openrouter.ai/api/v1");
        let provider = json!({
            "provider": {
                "openrouter": {
                    "options": { "baseURL": base, "apiKey": "{env:OPENROUTER_API_KEY}" }
                }
            }
        });
        config::add(env, provider);
        config::ask(env, "OPENCODE", config::rules("build"), asks);
    }
    fn prefers_native_steer_rpc(&self) -> bool {
        true
    }
}
