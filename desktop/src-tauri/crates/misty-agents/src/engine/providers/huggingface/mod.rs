//! Hugging Face's models, through OpenCode.

use serde_json::json;

use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::agent::Env;
use crate::engine::providers::opencode::{self, config};

pub struct HuggingFace;

impl Agent for HuggingFace {
    fn id(&self) -> &'static str {
        "huggingface"
    }
    fn name(&self) -> &'static str {
        "Hugging Face"
    }
    fn binary(&self) -> &'static str {
        "opencode"
    }
    opencode::ways!();
    fn asking_env(&self, asks: bool, env: &mut Env) {
        let base = config::address(env, "HF_BASE_URL", "https://router.huggingface.co/v1");
        let provider = json!({
            "provider": {
                "huggingface": {
                    "npm": "@ai-sdk/openai-compatible",
                    "name": "Hugging Face",
                    "options": { "baseURL": base, "apiKey": "{env:HF_TOKEN}" }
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
