use std::sync::Arc;

use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine::approvals::{Grant, RequestKind};
use crate::engine::engine::EngineKind;
use crate::engine::ids::{ThreadId, TurnId};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GateAsk {
    pub engine: EngineKind,
    pub thread: ThreadId,
    pub turn: TurnId,
    pub kind: RequestKind,
    pub tool: String,
    pub input: Value,
    pub rule: Option<String>,
    pub plan_approved: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", content = "message", rename_all = "snake_case")]
pub enum GateVerdict {
    Allow,
    Ask,
    Deny(String),
}

pub trait Gate: Send + Sync {
    fn decide(&self, ask: GateAsk) -> BoxFuture<'static, GateVerdict>;
    fn granted(&self, _grant: Grant) {}
}

pub struct AskEverything;

impl Gate for AskEverything {
    fn decide(&self, _ask: GateAsk) -> BoxFuture<'static, GateVerdict> {
        Box::pin(async { GateVerdict::Ask })
    }
}

pub type SharedGate = Arc<dyn Gate>;
