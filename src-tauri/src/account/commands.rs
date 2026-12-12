use crate::app::error::{APIError, APIResult};

#[tauri::command]
pub fn server_configured_url(webview: tauri::Webview) -> APIResult<Option<String>> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err(APIError::Unavailable(
            "Only the trusted Misty shell can read the server's address.".into(),
        ));
    }
    Ok(std::env::var("MISTY_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty()))
}

pub(crate) use crate::account::api_cache::{
    __cmd__api_cache_clear, __cmd__api_cache_delete_prefix, __cmd__api_cache_get,
    __cmd__api_cache_put, __tauri_command_name_api_cache_clear,
    __tauri_command_name_api_cache_delete_prefix, __tauri_command_name_api_cache_get,
    __tauri_command_name_api_cache_put, api_cache_clear, api_cache_delete_prefix, api_cache_get,
    api_cache_put,
};
pub(crate) use crate::account::http::{
    __cmd__auth_http_cancel, __cmd__auth_http_read, __cmd__auth_http_start,
    __tauri_command_name_auth_http_cancel, __tauri_command_name_auth_http_read,
    __tauri_command_name_auth_http_start, auth_http_cancel, auth_http_read, auth_http_start,
};
pub(crate) use crate::account::session::{
    __cmd__auth_host_proof, __cmd__auth_room_ticket, __cmd__auth_session_capture,
    __cmd__auth_session_forget, __cmd__auth_session_restore, __tauri_command_name_auth_host_proof,
    __tauri_command_name_auth_room_ticket,
    __tauri_command_name_auth_session_capture, __tauri_command_name_auth_session_forget,
    __tauri_command_name_auth_session_restore, auth_host_proof, auth_room_ticket,
    auth_session_capture, auth_session_forget, auth_session_restore,
};
pub(crate) use crate::account::signed_in_user::{
    __cmd__check_system, __cmd__save_authenticated_user, __cmd__sign_out_misty,
    __tauri_command_name_check_system, __tauri_command_name_save_authenticated_user,
    __tauri_command_name_sign_out_misty, check_system, save_authenticated_user, sign_out_misty,
};
