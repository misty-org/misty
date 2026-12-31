//! Any other agent that speaks ACP, about which Misty knows nothing.

use crate::engine::capabilities::{Capabilities, ACP};
use crate::engine::harness::{OpenSession, Trust};
use crate::engine::modes::{accept_edits_id, MistyMode, NativeMode};
use crate::engine::providers::acp::agent::Agent;
use crate::engine::transport::CommandSpec;

pub struct Generic;

impl Agent for Generic {
    fn id(&self) -> &'static str {
        "acp"
    }
    fn name(&self) -> &'static str {
        "ACP"
    }
    fn args(&self) -> &'static [&'static str] {
        &[]
    }
    fn capabilities(&self) -> Capabilities {
        ACP
    }
    fn misty_decides(&self) -> bool {
        false
    }
    fn prefers_native_steer_rpc(&self) -> bool {
        true
    }
    fn trust(&self, listed: &[String]) -> Trust {
        Trust {
            accept_edits: accept_edits_id(listed).is_some(),
            auto: listed.iter().any(|id| id == "auto"),
            full_access: false,
        }
    }
    fn native_mode(&self, mode: MistyMode, listed: &[String]) -> Option<NativeMode> {
        Some(NativeMode::Acp {
            mode_id: match mode {
                MistyMode::AcceptEdits => accept_edits_id(listed).map(str::to_owned),
                MistyMode::Auto => Some("auto".to_owned()),
                MistyMode::Plan => Some("plan".to_owned()),
                _ => None,
            },
        })
    }
    fn command(&self, open: &OpenSession, _native: Option<&NativeMode>) -> CommandSpec {
        CommandSpec {
            program: open.binary.clone(),
            args: open.args.clone(),
            env: open.env.clone(),
            cwd: open.folder.clone(),
        }
    }
}
