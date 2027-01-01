//! Puts the guard in front of whoever else decides, so that every way an engine has of asking goes through it.

use std::path::PathBuf;
use std::sync::Arc;

use futures_util::future::BoxFuture;

use super::{act_of, guard, may_hold, Place};
use crate::engine::approvals::{Grant, RequestKind};
use crate::engine::engine::EngineKind;
use crate::engine::gate::{Gate, GateAsk, GateVerdict, SharedGate};
use crate::engine::hosted::HostedSpec;

const FAILED: &str =
    "Misty couldn't check whether this loses something, so a person has to look at it.";

struct Guarded {
    place: Arc<Place>,
    gate: SharedGate,
}

/// Why this step waits for a person. A guard that fails holds the step too.
async fn held(place: Arc<Place>, ask: &GateAsk) -> Option<String> {
    let act = act_of(ask.kind, &ask.tool, &ask.input)?;
    let looked = tokio::task::spawn_blocking(move || guard(&act, &place)).await;
    match looked {
        Ok(found) => found.map(|hold| hold.why),
        Err(_) => Some(FAILED.to_owned()),
    }
}

impl Gate for Guarded {
    fn decide(&self, ask: GateAsk) -> BoxFuture<'static, GateVerdict> {
        let place = Arc::clone(&self.place);
        let gate = Arc::clone(&self.gate);
        Box::pin(async move {
            let Some(why) = held(place, &ask).await else {
                return gate.decide(ask).await;
            };
            // What is refused anyway stays refused. Nobody but a person can say yes.
            match gate.decide(ask).await {
                refused @ GateVerdict::Deny(_) => refused,
                _ => GateVerdict::Hold(why),
            }
        })
    }

    fn guards(&self) -> bool {
        true
    }

    fn wall(&self, ask: GateAsk) -> BoxFuture<'static, Option<String>> {
        let place = Arc::clone(&self.place);
        Box::pin(async move { held(place, &ask).await })
    }

    fn granted(&self, grant: Grant) {
        self.gate.granted(grant);
    }
}

pub fn place_of(spec: &HostedSpec) -> Place {
    let mut folders: Vec<PathBuf> = vec![spec.folder.clone()];
    for folder in spec.extra_dirs.iter().chain(&spec.writable) {
        if !folders.contains(folder) {
            folders.push(folder.clone());
        }
    }
    Place {
        folders,
        env: spec.env.clone(),
        typed_unseen: spec.engine == EngineKind::Codex,
        strict: false,
    }
}

pub fn gate(gate: SharedGate, place: Place) -> SharedGate {
    Arc::new(Guarded {
        place: Arc::new(place),
        gate,
    })
}

/// Whether a saved yes may answer this at once. When it can't, the guard looks first.
pub fn may_skip(kind: RequestKind, tool: &str, input: &serde_json::Value) -> bool {
    act_of(kind, tool, input).is_none_or(|act| !may_hold(&act))
}

/// Asks the gate, or only the guard when the person gave a lasting yes to this before.
pub async fn ask(gate: &SharedGate, ask: GateAsk, granted: bool) -> GateVerdict {
    if !granted {
        return gate.decide(ask).await;
    }
    match gate.wall(ask).await {
        Some(why) => GateVerdict::Hold(why),
        None => GateVerdict::Allow,
    }
}
