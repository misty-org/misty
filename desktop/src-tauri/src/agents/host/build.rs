//! Build's way to the background program, which looks after pull requests, chats' own computers and swarms.

use misty_core::protocol::{ClientMessage, Reply};

use super::commands::{ask, person_window};

/// Asks one thing about Build, as JSON, and answers in JSON.
#[tauri::command]
pub async fn host_build(
    webview: tauri::Webview,
    area: String,
    asked: String,
) -> Result<String, String> {
    person_window(&webview)?;
    match ask(ClientMessage::Build { area, ask: asked }).await? {
        Reply::Json(answer) => Ok(answer),
        _ => Err("Misty's background program is an older version. Restart Misty.".into()),
    }
}
