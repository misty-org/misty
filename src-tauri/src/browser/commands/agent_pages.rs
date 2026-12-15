pub(crate) use crate::browser::agent_pages::action_confirm::{
    __cmd__agent_action_confirm, __tauri_command_name_agent_action_confirm, agent_action_confirm,
};
#[cfg(desktop)]
pub(crate) use crate::browser::agent_pages::agent_control::{
    __cmd__browser_agent_execute_bounded, __cmd__browser_agent_execution_cancel,
    __tauri_command_name_browser_agent_execute_bounded,
    __tauri_command_name_browser_agent_execution_cancel, browser_agent_execute_bounded,
    browser_agent_execution_cancel,
};
#[cfg(desktop)]
pub(crate) use crate::browser::agent_pages::page_tools::{
    __cmd__browser_clear_website_data, __cmd__browser_webview_stop,
    __tauri_command_name_browser_clear_website_data, __tauri_command_name_browser_webview_stop,
    browser_clear_website_data, browser_webview_stop,
};
#[cfg(desktop)]
pub(crate) use crate::browser::agent_pages::agent_tab_close::{
    __cmd__browser_listening_ports, __cmd__browser_webview_eval,
    __tauri_command_name_browser_listening_ports, __tauri_command_name_browser_webview_eval,
    browser_listening_ports, browser_webview_eval,
};
#[cfg(desktop)]
pub(crate) use crate::browser::recording::{
    __cmd__browser_recording_start, __cmd__browser_recording_status,
    __cmd__browser_recording_stop, __cmd__browser_recordings_list,
    __tauri_command_name_browser_recording_start, __tauri_command_name_browser_recording_status,
    __tauri_command_name_browser_recording_stop, __tauri_command_name_browser_recordings_list,
    browser_recording_start, browser_recording_status, browser_recording_stop,
    browser_recordings_list,
};
