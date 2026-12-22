//! Space file-claim coordination tool (`space_claims` / `space.claims`).
//!
//! Extracted out of `agent_memory.rs` so Space coordination stays intact when
//! server-backed unified agent memory is retired.

use serde_json::{json, Value};

pub(crate) const SPACE_CLAIMS: &str = "space_claims";
pub(crate) const INTERNAL_NAME: &str = "space.claims";
pub(crate) const WIRE_NAMES: [&str; 1] = [SPACE_CLAIMS];

pub(crate) const INSTRUCTIONS: &str =
    "space_claims lists the files other members' agents are changing \
in this Space right now; check it before changing files others may be working on.";

pub(crate) fn instructions(run_id: &str) -> Option<&'static str> {
    super::run_place::in_space(run_id).then_some(INSTRUCTIONS)
}

pub(crate) fn internal_name(run_id: &str, wire: &str) -> Option<&'static str> {
    if wire == SPACE_CLAIMS && super::run_place::in_space(run_id) {
        Some(INTERNAL_NAME)
    } else {
        None
    }
}

pub(crate) fn tool_schema() -> Value {
    json!({
        "name": SPACE_CLAIMS,
        "description": "List the files other members' agents in this Space are changing right now, with whose agent it is and what it is doing. Paths are relative to each agent's own folder.",
        "inputSchema": { "type": "object", "additionalProperties": false, "properties": {} },
        "annotations": { "readOnlyHint": true },
    })
}

pub(crate) fn offered(run_id: &str) -> Vec<Value> {
    if super::run_place::in_space(run_id) {
        vec![tool_schema()]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_is_read_only_space_claims() {
        let schema = tool_schema();
        assert_eq!(schema["name"], SPACE_CLAIMS);
        assert_eq!(schema["annotations"]["readOnlyHint"], true);
    }
}
