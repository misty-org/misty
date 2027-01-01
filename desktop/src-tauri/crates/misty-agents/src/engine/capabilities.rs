//! What Misty has to know about an agent before it runs. The rest an agent says itself, once it is open.

use crate::engine::engine::EngineKind;
use crate::engine::providers;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// It can work out a plan first and wait until the person approves it.
    pub emits_proposed_plan: bool,
    /// It says what a turn cost.
    pub reports_cost: bool,
    /// It says what it used while a turn still runs.
    pub counts_during_turn: bool,
}

impl Capabilities {
    pub fn for_engine(engine: EngineKind) -> Self {
        providers::of(engine).capabilities()
    }
}
