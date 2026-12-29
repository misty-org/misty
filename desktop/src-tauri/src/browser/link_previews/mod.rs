use misty_core::link_preview::LinkPreview;

#[tauri::command]
pub async fn link_preview_fetch(url: String) -> Result<Option<LinkPreview>, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    Ok(misty_core::link_preview::preview(&url).await)
}
