use super::*;

pub(in crate::browser) async fn first_load(app: &AppHandle, id: &str) -> bool {
    let started = tokio::time::Instant::now();
    loop {
        let elapsed = started.elapsed();
        if let Ok(view) = AgentPage::open(app, id) {
            let blank = view
                .url()
                .map(|url| url.as_str() == "about:blank")
                .unwrap_or(true);
            let check = call(&view, "waitCheck", json!({})).await.ok();
            let ready = check
                .as_ref()
                .is_some_and(|check| check["complete"] == true);
            let challenge = check
                .as_ref()
                .is_some_and(|check| check["challenge"] == true);
            if !blank && ready && !(challenge && elapsed < Duration::from_secs(20)) {
                return true;
            }
            if elapsed > Duration::from_secs(if blank { 15 } else { 25 }) {
                return false;
            }
        } else if elapsed > Duration::from_secs(15) {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}
