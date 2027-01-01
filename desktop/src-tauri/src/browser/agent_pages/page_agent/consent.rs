use super::*;

/// Clears what covers a page that just loaded: a cookie banner once, and up to two popups, which often
/// come a few seconds later. Nothing is ever accepted.
pub(crate) fn answer_consent_after_load(view: AgentPage) {
    tauri::async_runtime::spawn(async move {
        let mut consent = false;
        let mut popups = 0;
        for wait in [1_200, 1_800, 3_000, 4_000] {
            tokio::time::sleep(Duration::from_millis(wait)).await;
            consent = consent || did(&view, "declineConsent").await;
            if popups < 2 && did(&view, "dismissPopup").await {
                popups += 1;
            }
        }
    });
}

async fn did(view: &AgentPage, operation: &str) -> bool {
    let done = call(view, operation, json!({})).await.unwrap_or_default();
    if done["done"].as_str().is_none_or(str::is_empty) {
        return false;
    }
    let _ = call(view, "settle", json!({ "quietMs": 300 })).await;
    true
}
