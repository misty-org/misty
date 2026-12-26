//! Unified Action Catalog & Guardrail Gate for Misty.
//!
//! Single source of truth for every agent and Bot action across the desktop app,
//! headless `misty-agents` background host, TypeScript runtime, and Go server parity tests.

pub mod catalog;
pub mod gate;
mod team_limits;

#[cfg(test)]
mod tests;

pub use catalog::{
    catalog, export_actions_json, field_json_schema, lookup, valid_desktop_pages,
    writable_setting_allowlist, ActionHome, ActionSafety, ActionSpec, FixedLimit, ReadSensitivity,
    ResultAudience, UndoKind,
};
pub use gate::{
    evaluate_call, is_protected_default_branch, BotCardScope, CallerKind, GateDecision, GateInput,
    PermissionMode, TaintState, DEFAULT_PROTECTED_BRANCHES,
};
pub use team_limits::{names_an_id, PROJECT_ID_FIELD, TASK_ID_FIELDS};
