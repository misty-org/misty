// Navigation intents adapted from Orca's browser-pane/navigate/browser-reload-action.
// MIT, Copyright (c) 2026 Lovecast Inc. See NOTICE.
use crate::browser::*;

const UNAVAILABLE: &str = "This browser tab is unavailable.";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReloadRequest {
    id: String,
    #[serde(default)]
    bypass_cache: bool,
    scope_id: Option<String>,
}

#[derive(Debug, PartialEq)]
enum Action {
    Back,
    Forward,
    Reload,
    HardReload(Option<String>),
}

impl Action {
    fn permitted(&self, id: &str, profile: &str, session: Option<&BrowserSession>) -> bool {
        let preview = id.starts_with("preview-");
        match self {
            Self::HardReload(scope) => {
                scope.as_ref().is_none_or(|scope| scope.len() <= 128)
                    && super::find::eligible_page(id, scope.as_deref(), profile, session)
            }
            // Previews have no browser session. The native link to the original
            // terminal must also be verified before any navigation.
            _ if preview => super::find::eligible_page(id, None, profile, session),
            // Preserve navigation for existing tabs after human takeover.
            _ => session
                .and_then(|s| s.profile.as_deref())
                .is_none_or(|p| p == profile),
        }
    }
}

fn allowed(app: &AppHandle, owner: &str, id: &str, action: &Action) -> bool {
    let Some(profile) = app_windows::profile_for_owner(owner) else {
        return false;
    };
    let state = app.state::<BrowserSessionState>();
    let Ok(sessions) = state.sessions.lock() else {
        return false;
    };
    action.permitted(id, &profile, sessions.get(id))
}

async fn navigate(
    caller: Webview,
    app: AppHandle,
    id: String,
    action: Action,
) -> Result<(), String> {
    let owner = caller.label().to_owned();
    if !app_windows::is_person_window(&owner) || !allowed(&app, &owner, &id, &action) {
        return Err(UNAVAILABLE.into());
    }
    let ok = match action {
        Action::Back => crate::browser::cef_bridge::go_back(&app, id).await?,
        Action::Forward => crate::browser::cef_bridge::go_forward(&app, id).await?,
        Action::Reload => crate::browser::cef_bridge::reload(&app, id, false).await?,
        Action::HardReload(_) => crate::browser::cef_bridge::reload(&app, id, true).await?,
    };
    if ok {
        Ok(())
    } else {
        Err(UNAVAILABLE.into())
    }
}

#[allow(dead_code)]
async fn _legacy_navigate_unused(
    caller: Webview,
    app: AppHandle,
    id: String,
    action: Action,
) -> Result<(), String> {
    let owner = caller.label().to_owned();
    let webview = app.get_webview(&webview_label(&id)?).ok_or(UNAVAILABLE)?;
    if !app_windows::is_person_window(&owner)
        || webview.window().label() != owner
        || !allowed(&app, &owner, &id, &action)
    {
        return Err(UNAVAILABLE.into());
    }
    #[cfg(target_os = "macos")]
    {
        use objc2::runtime::AnyObject;
        use objc2_web_kit::WKWebView;
        let (send, receive) = tokio::sync::oneshot::channel();
        webview
            .with_webview(move |platform| {
                if objc2_foundation::MainThreadMarker::new().is_none()
                    || send.is_closed()
                    || !allowed(&app, &owner, &id, &action)
                {
                    return;
                }
                // SAFETY: Tauri lends the registered WKWebView on the owning thread.
                // Native history methods cannot be replaced by page JavaScript.
                let view: &WKWebView = unsafe { &*platform.inner().cast() };
                if id.starts_with("preview-") && !pages::create::can_find_preview(view, &owner, &id)
                {
                    return;
                }
                // SAFETY: WKWebView returns nullable WKNavigation objects. Do not retain
                // them or read any URL or page data. No cache or profile data is deleted.
                unsafe {
                    let _: *mut AnyObject = match action {
                        Action::Back => objc2::msg_send![view, goBack],
                        Action::Forward => objc2::msg_send![view, goForward],
                        Action::Reload => objc2::msg_send![view, reload],
                        Action::HardReload(_) => objc2::msg_send![view, reloadFromOrigin],
                    };
                }
                let _ = send.send(());
            })
            .map_err(|_| UNAVAILABLE)?;
        tokio::time::timeout(Duration::from_secs(5), receive)
            .await
            .map_err(|_| UNAVAILABLE)?
            .map_err(|_| UNAVAILABLE.to_owned())
    }
    #[cfg(not(target_os = "macos"))]
    {
        if id.starts_with("preview-") {
            return Err(UNAVAILABLE.into());
        }
        match action {
            Action::Back => webview.eval("history.back()"),
            Action::Forward => webview.eval("history.forward()"),
            Action::Reload => webview.reload(),
            Action::HardReload(_) => return Err(UNAVAILABLE.into()),
        }
        .map_err(|_| UNAVAILABLE.to_owned())
    }
}

#[tauri::command]
pub async fn browser_webview_reload(
    caller: Webview,
    app: AppHandle,
    request: ReloadRequest,
) -> Result<(), String> {
    let action = if request.bypass_cache {
        Action::HardReload(request.scope_id)
    } else {
        Action::Reload
    };
    navigate(caller, app, request.id, action).await
}

#[tauri::command]
pub async fn browser_webview_back(
    caller: Webview,
    app: AppHandle,
    request: BrowserWebviewIdRequest,
) -> Result<(), String> {
    navigate(caller, app, request.id, Action::Back).await
}

#[tauri::command]
pub async fn browser_webview_forward(
    caller: Webview,
    app: AppHandle,
    request: BrowserWebviewIdRequest,
) -> Result<(), String> {
    navigate(caller, app, request.id, Action::Forward).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hard_reload_requires_explicit_current_person_and_profile() {
        let profile = "af9f78d6-4aa0-402e-a43c-011de2939232";
        let id = "agent-example";
        let scope = "person-1";
        let mut page = BrowserSession {
            profile: Some(profile.to_owned()),
            scope_id: scope.to_owned(),
            ..BrowserSession::default()
        };
        let hard = Action::HardReload(Some(scope.to_owned()));
        assert!(hard.permitted(id, profile, Some(&page)));
        assert!(!hard.permitted(id, "other", Some(&page)));
        assert!(!hard.permitted(id, profile, None));
        assert!(!Action::HardReload(None).permitted(id, profile, Some(&page)));
        page.agent_input_locked = true;
        assert!(!hard.permitted(id, profile, Some(&page)));
        page.agent_input_locked = false;
        page.scope_id = "person-2".into();
        assert!(!hard.permitted(id, profile, Some(&page)));
        for action in [Action::Back, Action::Forward, Action::Reload] {
            assert!(action.permitted(id, profile, Some(&page)));
            assert!(!action.permitted(id, "other", Some(&page)));
        }
    }

    #[test]
    fn preview_cannot_alias_a_profile_or_a_malformed_id() {
        let id = format!("preview-{}", uuid::Uuid::new_v4());
        for action in [
            Action::Back,
            Action::Forward,
            Action::Reload,
            Action::HardReload(None),
        ] {
            assert!(action.permitted(&id, "profile", None));
            assert!(!action.permitted("preview-malformed", "profile", None));
            assert!(!action.permitted(&id, "profile", Some(&BrowserSession::default())));
        }
        assert!(!Action::HardReload(Some("person-1".into())).permitted(&id, "profile", None));
    }

    #[test]
    fn defaults_to_ordinary_reload_without_arbitrary_url_or_action_fields() {
        assert!(
            !serde_json::from_value::<ReloadRequest>(json!({"id":"agent-x"}))
                .unwrap()
                .bypass_cache
        );
        assert!(
            serde_json::from_value::<ReloadRequest>(
                json!({"id":"agent-x","scopeId":"person-1","bypassCache":true})
            )
            .unwrap()
            .bypass_cache
        );
        for bad in [
            json!({"id":"agent-x","url":"about:blank"}),
            json!({"id":"agent-x","action":"goTo"}),
            json!({"id":"agent-x","bypassCache":1}),
        ] {
            assert!(serde_json::from_value::<ReloadRequest>(bad).is_err());
        }
    }
}
