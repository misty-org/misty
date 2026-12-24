//! Unified Action Catalog & Guardrail Gate for Misty.
//!
//! Single source of truth for every agent and Bot action across the desktop app,
//! headless `misty-agents` background host, TypeScript runtime, and Go server parity tests.

pub mod catalog;
pub mod gate;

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
