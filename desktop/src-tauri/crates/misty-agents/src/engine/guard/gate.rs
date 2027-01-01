//! Puts the guard in front of whoever else decides, so that every way an engine has of asking goes through it.

use std::sync::Arc;

use futures_util::future::BoxFuture;

use super::{act_of, guard, Place};
use crate::engine::approvals::{Grant, RequestKind};
use crate::engine::gate::{Gate, GateAsk, GateVerdict, SharedGate};
use crate::engine::hosted::HostedSpec;

struct Guarded {
    place: Arc<Place>,
    gate: SharedGate,
}

/// Why this step waits for a person.
async fn held(place: Arc<Place>, ask: &GateAsk) -> Option<String> {
    let act = act_of(ask.kind, &ask.tool, &ask.input)?;
    guard(&act, &place).await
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
    Place {
        folder: spec.folder.clone(),
        env: spec
            .env
            .iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect(),
        ..Place::default()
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
    act_of(kind, tool, input).is_none()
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
