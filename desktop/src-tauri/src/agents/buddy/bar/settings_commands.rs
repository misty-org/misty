//! Commands for what surrounds a turn: hotkeys, speech, cards, routines and drawing.

use super::*;

#[tauri::command]
pub fn buddy_hotkeys_get(webview: Webview) -> Result<super::super::hotkeys::HotkeyConfig, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::hotkeys::config())
}

#[tauri::command]
pub fn buddy_hotkeys_set(
    webview: Webview,
    config: super::super::hotkeys::HotkeyConfig,
) -> Result<super::super::hotkeys::HotkeyConfig, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::hotkeys::set_config(config))
}

#[tauri::command]
pub fn buddy_tts_get(webview: Webview) -> Result<serde_json::Value, String> {
    check_allowed_window(&webview)?;
    Ok(serde_json::json!({
        "config": super::super::tts::config(),
        "keys": super::super::tts::byo_key_status(),
    }))
}

#[tauri::command]
pub fn buddy_tts_set(
    webview: Webview,
    config: super::super::tts::TtsConfig,
) -> Result<super::super::tts::TtsConfig, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::tts::set_config(config))
}

#[tauri::command]
pub fn buddy_tts_set_key(
    webview: Webview,
    provider: String,
    key: String,
) -> Result<serde_json::Value, String> {
    check_allowed_window(&webview)?;
    super::super::tts::set_byo_key(&provider, &key)?;
    Ok(super::super::tts::byo_key_status())
}

#[tauri::command]
pub fn buddy_notch_geometry(
    webview: Webview,
) -> Result<super::super::win_platform::NotchGeometry, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::win_platform::notch_geometry())
}

#[tauri::command]
pub fn buddy_card_snapshot(
    webview: Webview,
) -> Result<super::super::rich_card::RichCardSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::rich_card::snapshot())
}

#[tauri::command]
pub fn buddy_card_dismiss(webview: Webview) -> Result<(), String> {
    check_allowed_window(&webview)?;
    super::super::rich_card::dismiss();
    Ok(())
}

#[tauri::command]
pub async fn buddy_card_ask_part(
    app: AppHandle,
    webview: Webview,
    part_label: String,
    description: Option<String>,
) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    let prompt = match description.filter(|d| !d.trim().is_empty()) {
        Some(d) => {
            format!("Explain the \"{part_label}\" part we just clicked ({d}) in 2 short sentences.")
        }
        None => format!("Explain the \"{part_label}\" part I just clicked in 2 short sentences."),
    };
    show_bar(false)?;
    buddy_bar_run(app, webview, prompt).await
}

#[tauri::command]
pub fn buddy_proactive_snapshot(
    webview: Webview,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::snapshot())
}

#[tauri::command]
pub fn buddy_proactive_update(
    webview: Webview,
    morning_scan_enabled: Option<bool>,
    morning_hour: Option<u8>,
    sources: Option<super::super::proactive::ProactiveSources>,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::update_settings(
        morning_scan_enabled,
        morning_hour,
        sources,
    ))
}

#[tauri::command]
pub fn buddy_proactive_scan(
    webview: Webview,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::run_local_scan())
}

#[tauri::command]
pub async fn buddy_proactive_confirm(
    app: AppHandle,
    webview: Webview,
    id: String,
) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    let prompt = super::super::proactive::confirm_card(&id)?;
    show_bar(false)?;
    buddy_bar_run(app, webview, prompt).await
}

#[tauri::command]
pub fn buddy_proactive_dismiss(
    webview: Webview,
    id: String,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::dismiss_card(&id))
}

#[tauri::command]
pub fn buddy_account_upsert(
    webview: Webview,
    slot: super::super::proactive::ConnectorAccountSlot,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    super::super::proactive::upsert_account_slot(slot)
}

#[tauri::command]
pub fn buddy_account_remove(
    webview: Webview,
    id: String,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::remove_account_slot(&id))
}

#[tauri::command]
pub fn buddy_routine_upsert(
    webview: Webview,
    routine: super::super::proactive::BuddyRoutine,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    super::super::proactive::upsert_routine(routine)
}

#[tauri::command]
pub fn buddy_routine_remove(
    webview: Webview,
    id: String,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::remove_routine(&id))
}

#[tauri::command]
pub fn buddy_draw_mode(webview: Webview, active: bool) -> Result<bool, String> {
    check_allowed_window(&webview)?;
    annotations::set_draw_mode(active)
}

#[tauri::command]
pub async fn buddy_submit_drawing(
    app: AppHandle,
    webview: Webview,
    strokes: Vec<annotations::UserStroke>,
    prompt: Option<String>,
) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    let region_ctx = annotations::commit_user_strokes(strokes)?;
    show_bar(true)?;
    let user_text = prompt.unwrap_or_default().trim().to_string();
    let combined = match (region_ctx, user_text.is_empty()) {
        (Some(ctx), true) => {
            format!("{ctx} What is inside this circled area and how can you help with it?")
        }
        (Some(ctx), false) => format!("{ctx} User request: {user_text}"),
        (None, false) => user_text,
        (None, true) => return Ok(snapshot_with_app(Some(&app))),
    };
    buddy_bar_run(app, webview, combined).await
}
