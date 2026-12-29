use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock, PoisonError},
    time::{Duration, Instant},
};

#[cfg(not(windows))]
use serde_json::json;
#[cfg(not(windows))]
use tauri::Emitter;
use tauri::{AppHandle, Manager, Runtime, Webview};

const SAME_NOTICE: Duration = Duration::from_secs(60);
const TITLE_CHARS: usize = 120;
const BODY_CHARS: usize = 200;
#[cfg(not(windows))]
const OPEN_EVENT: &str = "misty://agent-run-notice-open";

fn sent() -> &'static Mutex<HashMap<String, Instant>> {
    static SENT: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    SENT.get_or_init(Default::default)
}

fn first_ask(sent: &mut HashMap<String, Instant>, key: &str, now: Instant) -> bool {
    sent.retain(|_, at| now.saturating_duration_since(*at) < SAME_NOTICE);
    if sent.contains_key(key) {
        return false;
    }
    sent.insert(key.to_owned(), now);
    true
}

fn clip(text: &str, limit: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let mut clipped: String = text.chars().take(limit - 1).collect();
    clipped.push('…');
    clipped
}

fn misty_in_front<R: Runtime>(app: &AppHandle<R>) -> bool {
    #[cfg(target_os = "macos")]
    if misty_cef::chrome::has_keyboard() {
        return true;
    }
    app.windows()
        .values()
        .any(|window| window.is_focused().unwrap_or(false))
}

#[cfg(not(windows))]
fn open_chat(app: &AppHandle, label: &str, route: &str) {
    let Some(window) = app.get_webview(label).map(|webview| webview.window()) else {
        if let Some(window) = crate::browser::app_windows::primary(app) {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
        return;
    };
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
    let _ = app.emit_to(label, OPEN_EVENT, json!({ "route": route }));
}

#[cfg(target_os = "macos")]
fn show(app: &AppHandle, label: String, title: String, body: String, route: String) {
    let identifier = if tauri::is_dev() {
        "com.apple.Terminal".to_owned()
    } else {
        app.config().identifier.clone()
    };
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = mac_notification_sys::set_application(&identifier);
        let response = mac_notification_sys::Notification::new()
            .title(&title)
            .message(&body)
            .wait_for_click(true)
            .send();
        if matches!(
            response,
            Ok(mac_notification_sys::NotificationResponse::Click)
        ) {
            open_chat(&app, &label, &route);
        }
    });
}

#[cfg(target_os = "linux")]
fn show(app: &AppHandle, label: String, title: String, body: String, route: String) {
    let app = app.clone();
    std::thread::spawn(move || {
        let shown = notify_rust::Notification::new()
            .appname("Misty")
            .summary(&title)
            .body(&body)
            .action("default", "Open")
            .show();
        if let Ok(handle) = shown {
            handle.wait_for_action(|action| {
                if action == "default" {
                    open_chat(&app, &label, &route);
                }
            });
        }
    });
}

#[cfg(windows)]
fn show(app: &AppHandle, _label: String, title: String, body: String, _route: String) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app.notification().builder().title(title).body(body).show();
}

fn valid_run_notice_route(route: &str) -> bool {
    if route.is_empty() || route.len() > 2048 || route.chars().any(char::is_control) {
        return false;
    }
    let Some(rest) = route
        .strip_prefix("/work?")
        .or_else(|| route.strip_prefix("/bots?"))
        .or_else(|| route.strip_prefix("/spaces/"))
        .or_else(|| route.strip_prefix("/agents?"))
    else {
        return false;
    };
    if rest.is_empty() {
        return false;
    }
    let path = route.split(['?', '#']).next().unwrap_or("");
    !path.contains("//") && !path.split('/').any(|segment| segment == "..")
}

fn run_notice_due<R: Runtime>(
    app: &AppHandle<R>,
    webview: &Webview<R>,
    run_id: &str,
    kind: &str,
    route: &str,
) -> Result<bool, String> {
    super::local_runs::window_of_run(webview, run_id)?;
    if !matches!(kind, "finished" | "failed" | "needs-you") {
        return Err("That isn't something a notice says.".into());
    }
    if !valid_run_notice_route(route) {
        return Err("A notice opens a chat.".into());
    }
    let key = format!("{run_id}:{kind}");
    let first = first_ask(
        &mut sent().lock().unwrap_or_else(PoisonError::into_inner),
        &key,
        Instant::now(),
    );
    Ok(first && !misty_in_front(app))
}

fn message_notice_due<R: Runtime>(
    app: &AppHandle<R>,
    webview: &Webview<R>,
    message_id: &str,
    route: &str,
) -> Result<bool, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only the main workspace can send notices".into());
    }
    if !route.starts_with("/spaces/") && !route.starts_with("/bots?") {
        return Err("A notice opens a chat.".into());
    }
    let key = format!("{message_id}:message");
    let first = first_ask(
        &mut sent().lock().unwrap_or_else(PoisonError::into_inner),
        &key,
        Instant::now(),
    );
    Ok(first && !misty_in_front(app))
}

#[tauri::command]
pub fn agent_run_notify(
    app: AppHandle,
    webview: Webview,
    run_id: String,
    kind: String,
    title: String,
    body: String,
    route: String,
) -> Result<bool, String> {
    if !run_notice_due(&app, &webview, &run_id, &kind, &route)? {
        return Ok(false);
    }
    show(
        &app,
        webview.label().to_owned(),
        clip(&title, TITLE_CHARS),
        clip(&body, BODY_CHARS),
        route,
    );
    Ok(true)
}

#[tauri::command]
pub fn chat_message_notify(
    app: AppHandle,
    webview: Webview,
    message_id: String,
    title: String,
    body: String,
    route: String,
) -> Result<bool, String> {
    if !message_notice_due(&app, &webview, &message_id, &route)? {
        return Ok(false);
    }
    show(
        &app,
        webview.label().to_owned(),
        clip(&title, TITLE_CHARS),
        clip(&body, BODY_CHARS),
        route,
    );
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_notice_for_every_window_that_asks() {
        let mut sent = HashMap::new();
        let now = Instant::now();
        assert!(first_ask(&mut sent, "r1:finished", now));
        assert!(!first_ask(
            &mut sent,
            "r1:finished",
            now + Duration::from_secs(1)
        ));
        assert!(first_ask(&mut sent, "r1:needs-you", now));
        assert!(first_ask(&mut sent, "r1:finished", now + SAME_NOTICE));
    }

    #[test]
    fn long_text_is_clipped() {
        assert_eq!(clip("  Chat  ", 10), "Chat");
        assert_eq!(clip("abcdef", 4), "abc…");
    }

    #[test]
    fn run_notice_routes_allow_live_agent_pages_and_reject_arbitrary_routes() {
        for valid in [
            "/work?workspace=local-123",
            "/bots?bot=bot-1",
            "/bots?bot=bot-1&chat=chat-2",
            "/spaces/space-1/channels/chan-1",
            "/spaces/space-1/tasks/t-1?view=detail",
            "/agents?agent=a-1",
        ] {
            assert!(valid_run_notice_route(valid), "expected valid: {valid}");
        }
        for invalid in [
            "",
            "/work",
            "/work?",
            "/bots",
            "/bots?",
            "/spaces",
            "/spaces/",
            "/agents",
            "/agents?",
            "/settings",
            "/hub",
            "https://example.com/work?workspace=1",
            "//evil.example/work?workspace=1",
            "/spaces/../settings",
            "/spaces/space-1//channels",
            "/work?workspace=1\n/settings",
        ] {
            assert!(
                !valid_run_notice_route(invalid),
                "expected invalid: {invalid}"
            );
        }
    }
}
