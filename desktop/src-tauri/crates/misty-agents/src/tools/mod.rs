//! Unified Action Catalog & Guardrail Gate for Misty.
//!
//! Single source of truth for every agent and Bot action across the desktop app,
//! headless `misty-agents` background host, TypeScript runtime, and Go server parity tests.

pub mod action_id;
pub mod agent_comms;
mod card_gaps;
pub mod catalog;
pub mod codegen;
pub mod command_line;
pub mod comments;
pub mod computer;
pub mod gate;
mod input;
pub mod more;
pub mod office_ops;
pub mod orchestration;
pub mod page_keys;
pub mod permits;
mod rights;
mod setting_keys;
mod team_limits;

#[cfg(test)]
mod coverage_tests;
#[cfg(test)]
mod tests;

pub use action_id::{
    ActionId, BrowserHostAction, ChatWorkAction, DesktopAction, DeviceHostAction, FilesExtraAction,
    ForgeExtraAction, HeadlessOfficeAction, HostAction, HostExtraServerAction, TeamAction,
    WindowAction, WorktreeHostAction,
};
pub use card_gaps::{extract_host, site_origin, CardAddition, SiteAddition, SiteMode};
pub use catalog::{
    ask_read_only_tools, catalog, lookup, lookup_id, output_schema, valid_desktop_pages,
    window_action_spec, window_action_specs, ActionCallers, ActionExecution, ActionHome,
    ActionSafety, ActionSpec, FixedLimit, Permission, PolicyRuleSpec, ReadSensitivity,
    ResultAudience, UndoKind, POLICY_ONLY_RULES,
};
pub use codegen::{
    check_generated_files, export_actions_json, export_go_agentrules_tools,
    export_window_actions_ts, generated_files, write_generated_files, GeneratedFile,
};
pub use computer::ComputerAction;
pub use gate::{
    audience_of, could_hold_text, evaluate_call, is_own_chat, is_this_computer, BotCardScope,
    CallerKind, GateDecision, GateInput, PermissionMode, TaintState,
};
pub use input::{advertised_input_schema, check_input, field_json_schema, input_schema};
pub use more::{DeviceStep, ForgeStep, HubStep, McpStep, OwnStep, PageStep, SpaceStep, WindowStep};
pub use permits::{
    carries, decide, need_of, own_permit_payload, place_of, reads_private, CarriedFrom, Need, Page,
    PermitDecision, PermitInput, ReadSource, RuleValue, Rules, Verdict,
};
#[cfg(feature = "daemon")]
pub(crate) use rights::right_of;
pub use setting_keys::writable_setting_allowlist;
pub use team_limits::{names_an_id, PROJECT_ID_FIELD, TASK_ID_FIELDS};
