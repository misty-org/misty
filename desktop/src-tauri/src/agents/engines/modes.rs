pub(crate) use misty_agents::starts::modes::*;
use serde::Serialize;

use super::Engine;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NamedMode {
    pub id: &'static str,
    pub label: String,
    pub kind: ModeKind,
}

pub(crate) fn named(engine: &dyn Engine) -> Vec<NamedMode> {
    offered(engine)
        .into_iter()
        .map(|mode| NamedMode {
            id: mode.id,
            label: label(engine.id(), mode.kind),
            kind: mode.kind,
        })
        .collect()
}

#[cfg(test)]
#[path = "modes_tests.rs"]
mod tests;
