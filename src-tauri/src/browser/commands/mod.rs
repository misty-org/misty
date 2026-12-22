mod agent_pages;
mod app_windows;
mod pages;
mod page_media;
mod site_data;

pub(crate) use agent_pages::*;
pub(crate) use app_windows::*;
#[cfg(desktop)]
pub(crate) use crate::browser::search_suggest::{
    __cmd__browser_search_suggest, __tauri_command_name_browser_search_suggest, browser_search_suggest,
};
#[cfg(desktop)]
pub(crate) use crate::browser::cef_commands::{
    __cmd__browser_agent_take_control, __cmd__browser_cdp_grant_create,
    __cmd__browser_cdp_grant_revoke, __cmd__browser_cef_status, __cmd__browser_cef_tab_register,
    __cmd__browser_devtools_toggle, __cmd__browser_download_control,
    __cmd__browser_downloads_list, __cmd__browser_extension_install_unpacked,
    __cmd__browser_extension_install_web_store,
    __cmd__browser_extension_set_enabled,
    __cmd__browser_extension_set_pinned, __cmd__browser_extension_uninstall,
    __cmd__browser_extensions_list, __cmd__browser_webstore_sync_state,
    __tauri_command_name_browser_agent_take_control,
    __tauri_command_name_browser_cdp_grant_create, __tauri_command_name_browser_cdp_grant_revoke,
    __tauri_command_name_browser_cef_status, __tauri_command_name_browser_cef_tab_register,
    __tauri_command_name_browser_devtools_toggle, __tauri_command_name_browser_download_control,
    __tauri_command_name_browser_downloads_list,
    __tauri_command_name_browser_extension_install_unpacked,
    __tauri_command_name_browser_extension_install_web_store,
   
    __tauri_command_name_browser_extension_set_enabled,
    __tauri_command_name_browser_extension_set_pinned,
    __tauri_command_name_browser_extension_uninstall, __tauri_command_name_browser_extensions_list,
    __tauri_command_name_browser_webstore_sync_state,
    browser_agent_take_control, browser_cdp_grant_create, browser_cdp_grant_revoke,
    browser_cef_status, browser_cef_tab_register, browser_devtools_toggle,
    browser_download_control, browser_downloads_list, browser_extension_install_unpacked,
    browser_extension_install_web_store,
    browser_extension_set_enabled,
    browser_extension_set_pinned, browser_extension_uninstall, browser_extensions_list,
    browser_webstore_sync_state,
};
#[cfg(desktop)]
pub(crate) use crate::browser::web_history::{
    __cmd__browser_history_record, __cmd__browser_history_title, __cmd__browser_history_suggest, __cmd__browser_history_list, __cmd__browser_history_forget, __tauri_command_name_browser_history_record, __tauri_command_name_browser_history_title, __tauri_command_name_browser_history_suggest, __tauri_command_name_browser_history_list, __tauri_command_name_browser_history_forget, browser_history_record, browser_history_title, browser_history_suggest, browser_history_list, browser_history_forget,
};
#[cfg(desktop)]
pub(crate) use crate::browser::cef_commands::{
    __cmd__browser_tab_control, __tauri_command_name_browser_tab_control, browser_tab_control,
};
pub(crate) use pages::*;
pub(crate) use page_media::*;
pub(crate) use site_data::*;
