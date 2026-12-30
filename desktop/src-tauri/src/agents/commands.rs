use tauri::State;

use crate::app::error::APIResult;
use crate::app::runtime::MistyRuntime;

#[tauri::command]
pub async fn agents_device_snapshot(
    state: State<'_, MistyRuntime>,
) -> APIResult<serde_json::Value> {
    state.agents.device_snapshot().await
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;

pub(crate) use crate::agents::chats::commands::{
    __cmd__agent_chats_delete, __cmd__agent_chats_get, __cmd__agent_chats_list,
    __cmd__agent_chats_put, __cmd__agent_chats_swap, __tauri_command_name_agent_chats_delete,
    __tauri_command_name_agent_chats_get, __tauri_command_name_agent_chats_list,
    __tauri_command_name_agent_chats_put, __tauri_command_name_agent_chats_swap,
    agent_chats_delete, agent_chats_get, agent_chats_list, agent_chats_put, agent_chats_swap,
};
pub(crate) use crate::agents::connected_apps::commands::{
    __cmd__apps_grants_list, __cmd__apps_grants_revoke, __cmd__apps_request_decide,
    __cmd__apps_request_get, __tauri_command_name_apps_grants_list,
    __tauri_command_name_apps_grants_revoke, __tauri_command_name_apps_request_decide,
    __tauri_command_name_apps_request_get, apps_grants_list, apps_grants_revoke,
    apps_request_decide, apps_request_get,
};
pub(crate) use crate::agents::connected_apps::direct::commands::{
    __cmd__direct_apps_connect, __cmd__direct_apps_disconnect, __cmd__direct_apps_list,
    __tauri_command_name_direct_apps_connect, __tauri_command_name_direct_apps_disconnect,
    __tauri_command_name_direct_apps_list, direct_apps_connect, direct_apps_disconnect,
    direct_apps_list,
};
pub(crate) use crate::agents::keep_awake::{
    __cmd__power_keep_awake, __tauri_command_name_power_keep_awake, power_keep_awake,
};
pub(crate) use crate::agents::live_pages_memory::{
    __cmd__system_memory_pressure, __tauri_command_name_system_memory_pressure,
    system_memory_pressure,
};
pub(crate) use crate::agents::run_control::browser_log::{
    __cmd__agent_browser_log, __cmd__agent_browser_log_picture,
    __tauri_command_name_agent_browser_log, __tauri_command_name_agent_browser_log_picture,
    agent_browser_log, agent_browser_log_picture,
};
pub(crate) use crate::agents::run_control::local_runs::{
    __cmd__agent_run_cancel, __cmd__agent_run_follow, __cmd__agent_run_pause,
    __cmd__agent_run_publish, __cmd__agent_run_start, __tauri_command_name_agent_run_cancel,
    __tauri_command_name_agent_run_follow, __tauri_command_name_agent_run_pause,
    __tauri_command_name_agent_run_publish, __tauri_command_name_agent_run_start, agent_run_cancel,
    agent_run_follow, agent_run_pause, agent_run_publish, agent_run_start,
};
pub(crate) use crate::agents::run_control::local_tools::{
    __cmd__agent_tool_finish, __cmd__agent_tool_host_ready, __tauri_command_name_agent_tool_finish,
    __tauri_command_name_agent_tool_host_ready, agent_tool_finish, agent_tool_host_ready,
};
pub(crate) use crate::agents::run_control::run_ledger::{
    __cmd__agent_run_usage, __tauri_command_name_agent_run_usage, agent_run_usage,
};

pub(crate) use crate::agents::run_control::run_notices::{
    __cmd__chat_message_notify, __tauri_command_name_chat_message_notify, chat_message_notify,
};

pub(crate) use crate::agents::run_control::windows::{
    __cmd__agent_window_account, __tauri_command_name_agent_window_account, agent_window_account,
};
pub(crate) use crate::agents::shared_folders::commands::{
    __cmd__agents_forget_folder, __cmd__agents_share_folder,
    __tauri_command_name_agents_forget_folder, __tauri_command_name_agents_share_folder,
    agents_forget_folder, agents_share_folder,
};
