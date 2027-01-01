mod agent_pages;
mod app_windows;
mod page_media;
mod pages;
mod site_data;

pub(crate) use crate::browser::agent_pages::cursor::{
    __cmd__browser_agent_pacing_get, __cmd__browser_agent_pacing_set,
    __tauri_command_name_browser_agent_pacing_get, __tauri_command_name_browser_agent_pacing_set,
    browser_agent_pacing_get, browser_agent_pacing_set,
};
pub(crate) use crate::browser::agent_pages::live_picture::{
    __cmd__browser_live_picture_seen, __cmd__browser_live_picture_start,
    __cmd__browser_live_picture_stop, __tauri_command_name_browser_live_picture_seen,
    __tauri_command_name_browser_live_picture_start,
    __tauri_command_name_browser_live_picture_stop, browser_live_picture_seen,
    browser_live_picture_start, browser_live_picture_stop,
};
pub(crate) use crate::browser::agent_pages::picture_window::{
    __cmd__browser_live_picture_pop_in, __cmd__browser_live_picture_pop_out,
    __cmd__browser_live_picture_popped, __tauri_command_name_browser_live_picture_pop_in,
    __tauri_command_name_browser_live_picture_pop_out,
    __tauri_command_name_browser_live_picture_popped, browser_live_picture_pop_in,
    browser_live_picture_pop_out, browser_live_picture_popped,
};
pub(crate) use crate::browser::cef_commands::{
    __cmd__browser_devtools_toggle, __cmd__browser_download_control, __cmd__browser_downloads_list,
    __cmd__browser_extension_install_web_store, __cmd__browser_extension_set_enabled,
    __cmd__browser_extension_set_pinned, __cmd__browser_extension_uninstall,
    __cmd__browser_extensions_list, __cmd__browser_webstore_sync_state,
    __tauri_command_name_browser_devtools_toggle, __tauri_command_name_browser_download_control,
    __tauri_command_name_browser_downloads_list,
    __tauri_command_name_browser_extension_install_web_store,
    __tauri_command_name_browser_extension_set_enabled,
    __tauri_command_name_browser_extension_set_pinned,
    __tauri_command_name_browser_extension_uninstall, __tauri_command_name_browser_extensions_list,
    __tauri_command_name_browser_webstore_sync_state, browser_devtools_toggle,
    browser_download_control, browser_downloads_list, browser_extension_install_web_store,
    browser_extension_set_enabled, browser_extension_set_pinned, browser_extension_uninstall,
    browser_extensions_list, browser_webstore_sync_state,
};
pub(crate) use crate::browser::cef_commands::{
    __cmd__browser_tab_control, __tauri_command_name_browser_tab_control, browser_tab_control,
};
pub(crate) use crate::browser::search_suggest::{
    __cmd__browser_search_suggest, __tauri_command_name_browser_search_suggest,
    browser_search_suggest,
};
pub(crate) use crate::browser::web_history::{
    __cmd__browser_history_forget, __cmd__browser_history_list, __cmd__browser_history_record,
    __cmd__browser_history_suggest, __cmd__browser_history_title,
    __tauri_command_name_browser_history_forget, __tauri_command_name_browser_history_list,
    __tauri_command_name_browser_history_record, __tauri_command_name_browser_history_suggest,
    __tauri_command_name_browser_history_title, browser_history_forget, browser_history_list,
    browser_history_record, browser_history_suggest, browser_history_title,
};
pub(crate) use agent_pages::*;
pub(crate) use app_windows::*;
pub(crate) use page_media::*;
pub(crate) use pages::*;
pub(crate) use site_data::*;
