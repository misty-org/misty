//! Unified Action Catalog & Guardrail Gate for Misty.
//!
//! Single source of truth for every agent and Bot action across the desktop app,
//! headless `misty-agents` background host, TypeScript runtime, and Go server parity tests.

pub mod action_id;
mod card_gaps;
pub mod catalog;
pub mod codegen;
pub mod computer;
pub mod documents;
pub mod gate;
mod input;
pub mod office_ops;
pub mod orchestration;
mod team_limits;

#[cfg(test)]
mod tests;

pub use action_id::{
    ActionId, BrowserHostAction, DesktopAction, DeviceHostAction, FilesExtraAction,
    ForgeExtraAction, HeadlessOfficeAction, HostAction, HostExtraServerAction, ScreenHostAction,
    TeamAction, WindowAction, WorktreeHostAction,
};
pub use card_gaps::{extract_host, site_origin, CardAddition, SiteAddition, SiteMode};
pub use catalog::{
    ask_read_only_tools, catalog, chat_domain_actions, lookup, lookup_id, output_schema,
    valid_desktop_pages, window_action_spec, window_action_specs, writable_setting_allowlist,
    ActionCallers, ActionExecution, ActionHome, ActionSafety, ActionSpec, DomainInfo, FixedLimit,
    Permission, PolicyRuleSpec, ReadSensitivity, ResultAudience, UndoKind, HOST_DOMAINS,
    LOCAL_DOMAINS, POLICY_ONLY_RULES,
};
pub use codegen::{
    check_generated_files, export_actions_json, export_go_agentrules_tools,
    export_window_actions_ts, generated_files, write_generated_files, GeneratedFile,
};
pub use computer::ComputerAction;
pub use documents::{
    carries, decide, need_of, own_document_payload, place_of, reads_private, CarriedFrom,
    DocumentDecision, DocumentInput, Need, Page, ReadSource, RuleValue, Rules, Verdict,
};
pub use gate::{
    audience_of, evaluate_call, is_protected_default_branch, BotCardScope, CallerKind,
    GateDecision, GateInput, PermissionMode, TaintState, DEFAULT_PROTECTED_BRANCHES,
};
pub use input::{advertised_input_schema, check_input, field_json_schema, input_schema};
pub use team_limits::{names_an_id, PROJECT_ID_FIELD, TASK_ID_FIELDS};
