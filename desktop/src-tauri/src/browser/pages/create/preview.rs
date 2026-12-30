//! Local previews are isolated, short-lived pages. They have neither a BrowserSession nor
//! agent, grant, download or profile scripts, and tell only their owner's window what they do.
use super::*;
use misty_cef::{BrowserEngineEvent, KeyPress};
use std::sync::{Arc, LazyLock};
use tauri::EventTarget;

const UNAVAILABLE: &str = "This local preview is unavailable.";

struct Preview {
    /// The view that asked for the page.
    owner: String,
    /// Whether the terminal it came from is still that view's.
    current: Arc<dyn Fn() -> bool + Send + Sync>,
}

static PREVIEWS: LazyLock<Mutex<HashMap<String, Preview>>> = LazyLock::new(Mutex::default);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Action {
    Address,
    History,
    Find,
    Back,
    Forward,
    Reload,
    HardReload,
    NextTab,
    PreviousTab,
}

fn checked_origin(request: &BrowserWebviewCreateRequest) -> Result<Url, String> {
    let local = request.local_preview.as_ref().ok_or(UNAVAILABLE)?;
    if request.url != "about:misty-local-preview"
        || !request.parked
        || !request.scope_id.is_empty()
        || request.agent_run_id.is_some()
        || request.origin_space_id.is_some()
        || !request
            .id
            .strip_prefix("preview-")
            .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
    {
        return Err(UNAVAILABLE.into());
    }
    let url = external_url(&local.origin)?;
    if !matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
        || url.port().is_none_or(|port| port < 1024)
        || url.origin().ascii_serialization() != local.origin
    {
        return Err(UNAVAILABLE.into());
    }
    Ok(url)
}

fn same_site(origin: &url::Origin, target: &Url) -> bool {
    matches!(target.scheme(), "http" | "https")
        && target.username().is_empty()
        && target.password().is_none()
        && &target.origin() == origin
}

pub(super) async fn create(
    caller: Webview,
    app: AppHandle,
    request: BrowserWebviewCreateRequest,
) -> Result<(), String> {
    let initial = checked_origin(&request)?;
    let local = request.local_preview.as_ref().ok_or(UNAVAILABLE)?;
    let current = crate::project::terminal::status::local_preview_owner(
        &app,
        &caller,
        &local.mode_scope,
        &local.terminal_id,
        &local.folder,
        &local.origin,
    )
    .await?;
    let current: Arc<dyn Fn() -> bool + Send + Sync> = Arc::new(current);
    remember_main_macos_webview(&app, caller.window().label()).await?;
    let id = request.id.clone();
    if owner_of(&id).is_some() {
        return Err(UNAVAILABLE.into());
    }
    let started = crate::browser::cef_bridge::window_start(caller.window().label());
    let origin = initial.origin();
    let allowed = current.clone();
    misty_cef::previews::guard(&id, move |url| {
        Url::parse(url).is_ok_and(|url| same_site(&origin, &url)) && allowed()
    });
    PREVIEWS.lock().map_err(|_| UNAVAILABLE)?.insert(
        id.clone(),
        Preview {
            owner: caller.label().to_owned(),
            current,
        },
    );
    // It stays hidden until the pane that asked has placed it.
    let created = crate::browser::cef_bridge::create_tab(
        &app,
        caller.window(),
        misty_cef::tab::TabCreateSpec {
            id: id.clone(),
            url: initial.to_string(),
            profile_id: format!("{}{id}", misty_cef::profile::PRIVATE_TABS),
            bounds: misty_cef::tab::TabBounds {
                x: PARKED_POSITION.x,
                y: PARKED_POSITION.y,
                width: 1.,
                height: 1.,
            },
            scope_id: String::new(),
            headless: true,
            is_agent_tab: false,
            start_script: String::new(),
        },
    )
    .await;
    if !matches!(created, Ok(true)) {
        forget(&id);
        return Err(UNAVAILABLE.into());
    }
    if crate::browser::cef_bridge::window_start(caller.window().label()) != started {
        crate::browser::cef_bridge::close_tab(&app, id);
        return Err(UNAVAILABLE.into());
    }
    Ok(())
}

fn forget(id: &str) {
    misty_cef::previews::forget(id);
    preview_display::forget(id);
    if let Ok(mut previews) = PREVIEWS.lock() {
        previews.remove(id);
    }
}

/// The view a preview belongs to, while it still does.
fn owner_of(id: &str) -> Option<String> {
    let (owner, current) = PREVIEWS
        .lock()
        .ok()?
        .get(id)
        .map(|page| (page.owner.clone(), page.current.clone()))?;
    current().then_some(owner)
}

pub(in crate::browser) fn belongs_to(id: &str, owner: &str) -> bool {
    owner_of(id).is_some_and(|found| found == owner)
}

fn tell(app: &AppHandle, id: &str, event: &str, mut payload: Value) {
    let Some(owner) = owner_of(id) else { return };
    payload["id"] = json!(id);
    let _ = app.emit_to(EventTarget::webview(&owner), event, payload);
}

/// Handles what Chromium says about a preview. Its address, title and contents go no further.
pub(in crate::browser) fn take_event(app: &AppHandle, event: &BrowserEngineEvent) -> bool {
    let Some(id) = event.tab_id().filter(|id| misty_cef::previews::is(id)) else {
        return false;
    };
    match event {
        BrowserEngineEvent::PageState { loading, .. } => {
            tell(
                app,
                id,
                "misty://preview-load",
                json!({ "loading": loading }),
            );
        }
        BrowserEngineEvent::Focused { .. } => {
            tell(app, id, "misty://browser-focus", json!({}));
        }
        BrowserEngineEvent::PermissionAsked { ask_id, .. } => {
            let ask_id = ask_id.clone();
            let _ = app.run_on_main_thread(move || {
                misty_cef::site_data::answer_on_ui_thread(
                    &ask_id,
                    misty_cef::site_data::Answer::Dismiss,
                );
            });
        }
        BrowserEngineEvent::PageFailed { crashed: true, .. } => {
            let (app, id) = (app.clone(), id.to_owned());
            tauri::async_runtime::spawn(async move {
                let _ = crate::browser::cef_bridge::reload(&app, id, false).await;
            });
        }
        BrowserEngineEvent::Closed { .. } => {
            forget(id);
            crate::browser::cef_bridge::forget_page(id);
        }
        _ => {}
    }
    true
}

/// Chromium names keys by their Windows codes on every system.
fn action(key: &KeyPress) -> Option<Action> {
    const TAB: i32 = 0x09;
    const OPEN_BRACKET: i32 = 0xDB;
    const CLOSE_BRACKET: i32 = 0xDD;
    let code = key.windows_key_code;
    match (key.meta, key.shift, key.alt, key.ctrl) {
        (true, false, false, false) => match u8::try_from(code).map(char::from) {
            Ok('L') => Some(Action::Address),
            Ok('Y') => Some(Action::History),
            Ok('F') => Some(Action::Find),
            Ok('R') => Some(Action::Reload),
            _ if code == OPEN_BRACKET => Some(Action::Back),
            _ if code == CLOSE_BRACKET => Some(Action::Forward),
            _ => None,
        },
        (true, true, false, false) if code == i32::from(b'R') => Some(Action::HardReload),
        (true, true, false, false) | (true, false, true, false) => match code {
            OPEN_BRACKET => Some(Action::PreviousTab),
            CLOSE_BRACKET => Some(Action::NextTab),
            _ => None,
        },
        (false, false, false, true) if code == TAB => Some(Action::NextTab),
        (false, true, false, true) if code == TAB => Some(Action::PreviousTab),
        _ => None,
    }
}

/// Sends a preview's own few shortcuts to its owner. No other key leaves the page.
pub(in crate::browser) fn take_key(app: &AppHandle, key: &KeyPress) -> bool {
    let Some(action) = action(key) else {
        return false;
    };
    if !key.repeat {
        tell(
            app,
            &key.tab_id,
            "misty://preview-command",
            json!({ "action": action }),
        );
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(origin: &str) -> BrowserWebviewCreateRequest {
        serde_json::from_value(json!({
            "url":"about:misty-local-preview",
            "id":format!("preview-{}",uuid::Uuid::new_v4()),
            "parked":true, "x":0,"y":0,"width":1,"height":1,
            "localPreview":{"modeScope":"test","terminalId":"mode-terminal-one","folder":"/bound","origin":origin}
        })).unwrap()
    }

    #[test]
    fn accepts_only_canonical_loopback_origins_and_private_pages() {
        for origin in [
            "http://localhost:5173",
            "https://127.0.0.1:8080",
            "http://[::1]:65535",
        ] {
            assert!(checked_origin(&request(origin)).is_ok(), "{origin}");
        }
        for origin in [
            "https://example.org:5173",
            "http://localhost:80",
            "http://127.1:3000",
            "http://localhost:5173/path",
            "http://localhost:5173?q=1",
            "http://localhost:5173#token",
            "https://u:p@localhost:5173",
            "https://localhost.local:5173",
            "file:///tmp/test",
        ] {
            assert!(checked_origin(&request(origin)).is_err(), "{origin}");
        }
        let mut page = request("http://localhost:5173");
        assert!(external_url(&page.url).is_err());
        page.agent_run_id = Some("agent".into());
        assert!(checked_origin(&page).is_err());
        page.agent_run_id = None;
        page.id = "agent-one".into();
        assert!(checked_origin(&page).is_err());
    }

    #[test]
    fn restricts_navigation_to_the_selected_scheme_host_and_port() {
        let site = checked_origin(&request("http://localhost:3000"))
            .unwrap()
            .origin();
        assert!(same_site(
            &site,
            &Url::parse("http://localhost:3000/page").unwrap()
        ));
        for value in [
            "http://localhost:3001/",
            "https://localhost:3000/",
            "http://user@localhost:3000/",
            "http://127.0.0.1:3000/",
            "https://other.test/",
            "blob:http://localhost:3000/id",
        ] {
            assert!(!same_site(&site, &Url::parse(value).unwrap()), "{value}");
        }
    }

    #[test]
    fn a_preview_belongs_only_to_its_owner_and_only_while_current() {
        let current = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let seen = current.clone();
        PREVIEWS.lock().unwrap().insert(
            "preview-owned".into(),
            Preview {
                owner: "window-1".into(),
                current: Arc::new(move || seen.load(std::sync::atomic::Ordering::Relaxed)),
            },
        );
        assert!(belongs_to("preview-owned", "window-1"));
        assert!(!belongs_to("preview-owned", "window-2"));
        current.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(!belongs_to("preview-owned", "window-1"));
        forget("preview-owned");
        assert!(!belongs_to("preview-owned", "window-1"));
    }

    #[test]
    fn only_a_previews_own_chords_are_taken() {
        let key = |code: i32, held: &str| KeyPress {
            tab_id: "preview-x".into(),
            windows_key_code: code,
            character: None,
            shift: held.contains('s'),
            ctrl: held.contains('c'),
            alt: held.contains('a'),
            meta: held.contains('m'),
            repeat: false,
            editable: false,
        };
        for (code, held, expected) in [
            (0x4C, "m", Action::Address),
            (0x59, "m", Action::History),
            (0x46, "m", Action::Find),
            (0x52, "m", Action::Reload),
            (0x52, "ms", Action::HardReload),
            (0xDB, "m", Action::Back),
            (0xDD, "m", Action::Forward),
            (0xDB, "ma", Action::PreviousTab),
            (0xDD, "ms", Action::NextTab),
            (0x09, "c", Action::NextTab),
            (0x09, "cs", Action::PreviousTab),
        ] {
            assert_eq!(action(&key(code, held)), Some(expected));
        }
        for code in 0..=0xFF {
            for held in ["", "s", "a", "mc", "msa"] {
                assert_eq!(action(&key(code, held)), None);
            }
        }
        assert_eq!(
            serde_json::to_value(Action::HardReload).unwrap(),
            "hardReload"
        );
    }
}
