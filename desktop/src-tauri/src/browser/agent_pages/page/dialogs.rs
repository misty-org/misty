//! The dialogs an agent's pages open. A page does nothing until its dialog is answered, so each is answered
//! at once: leaving a page is accepted, and everything a page asks is declined.

use super::AgentPage;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};
use tauri::AppHandle;

/// What each page asked last, for the answer of the step that led to it.
static ASKED: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);

fn asked() -> MutexGuard<'static, HashMap<String, String>> {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn answer(app: &AppHandle, id: &str) {
    let Ok(page) = AgentPage::open(app, id) else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let Some(dialog) = page.held_dialog().await else {
            return;
        };
        let leaving = dialog["kind"] == "beforeunload";
        if !leaving {
            let words = dialog["message"].as_str().unwrap_or("");
            asked().insert(page.id().to_owned(), words.chars().take(300).collect());
        }
        page.answer_dialog(leaving).await;
    });
}

/// Takes what the page asked since the last time.
pub(in crate::browser) fn take(id: &str) -> Option<String> {
    asked().remove(id)
}
