//! Unified Action Catalog & Guardrail Gate for Misty.
//!
//! Single source of truth for every agent and Bot action across the desktop app,
//! headless `misty-agents` background host, TypeScript runtime, and Go server parity tests.

pub mod action_id;
pub mod agent_comms;
mod card_gaps;
pub mod catalog;
pub mod codegen;
pub mod comments;
pub mod computer;
pub mod gate;
mod input;
pub mod office_ops;
pub mod orchestration;
pub mod permits;
mod team_limits;

#[cfg(test)]
mod tests;

pub use action_id::{
    ActionId, BrowserHostAction, ChatWorkAction, DesktopAction, DeviceHostAction, FilesExtraAction,
    ForgeExtraAction, HeadlessOfficeAction, HostAction, HostExtraServerAction, ScreenHostAction,
    TeamAction, WindowAction, WorktreeHostAction,
};
pub use card_gaps::{extract_host, site_origin, CardAddition, SiteAddition, SiteMode};
pub use catalog::{
    ask_read_only_tools, catalog, lookup, lookup_id, output_schema, valid_desktop_pages,
    window_action_spec, window_action_specs, writable_setting_allowlist, ActionCallers,
    ActionExecution, ActionHome, ActionSafety, ActionSpec, FixedLimit, Permission, PolicyRuleSpec,
    ReadSensitivity, ResultAudience, UndoKind, POLICY_ONLY_RULES,
};
pub use codegen::{
    check_generated_files, export_actions_json, export_go_agentrules_tools,
    export_window_actions_ts, generated_files, write_generated_files, GeneratedFile,
};
pub use computer::ComputerAction;
pub use gate::{
    audience_of, could_hold_text, evaluate_call, is_protected_default_branch, BotCardScope,
    CallerKind, GateDecision, GateInput, PermissionMode, TaintState, DEFAULT_PROTECTED_BRANCHES,
};
pub use input::{advertised_input_schema, check_input, field_json_schema, input_schema};
pub use permits::{
    carries, decide, need_of, own_permit_payload, place_of, reads_private, CarriedFrom, Need, Page,
    PermitDecision, PermitInput, ReadSource, RuleValue, Rules, Verdict,
};
pub use team_limits::{names_an_id, PROJECT_ID_FIELD, TASK_ID_FIELDS};
