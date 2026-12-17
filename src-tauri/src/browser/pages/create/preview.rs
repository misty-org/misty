// Local previews are isolated, short-lived pages. They have neither a
// BrowserSession nor the agent, WebMCP, grant, download or profile scripts.
use super::*;

#[cfg(target_os = "macos")]
pub(super) mod shortcuts;

const UNAVAILABLE: &str = "This local preview is unavailable.";

#[cfg(any(target_os = "macos", test))]
fn checked_origin(request: &BrowserWebviewCreateRequest) -> Result<Url, String> {
    let local = request.local_preview.as_ref().ok_or(UNAVAILABLE)?;
    // An older desktop rejects this sentinel in external_url rather than
    // opening an unverified preview with the normal profile's cookies.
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

#[cfg(any(target_os = "macos", test))]
fn same_site(origin: &url::Origin, target: &Url) -> bool {
    matches!(target.scheme(), "http" | "https")
        && target.username().is_empty()
        && target.password().is_none()
        && &target.origin() == origin
}

// Orca's browser navigation watchdog, adapted to a private WKWebView. Keep
// URLs (including query, fragment and paths) out of the renderer event.
#[cfg(any(target_os = "macos", test))]
#[derive(Clone, Serialize)]
struct PreviewLoad<'a> {
    id: &'a str,
    loading: bool,
}

#[cfg(any(target_os = "macos", test))]
fn preview_load<'a>(
    id: &'a str,
    current: bool,
    origin: &url::Origin,
    url: &Url,
    loading: bool,
) -> Option<PreviewLoad<'a>> {
    (current && same_site(origin, url)).then_some(PreviewLoad { id, loading })
}

#[cfg(target_os = "macos")]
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
    let label = webview_label(&request.id)?;
    if app.get_webview(&label).is_some() {
        return Err(UNAVAILABLE.into());
    }
    remember_main_macos_webview(&app, caller.window().label())?;
    let origin = initial.origin();
    let route = shortcuts::Route::new(app.clone(), caller.label(), &request.id, current);
    let keys = std::sync::Arc::downgrade(&route);
    let load_route = keys.clone();
    let load_origin = origin.clone();
    let owner = caller.label().to_owned();
    let id = request.id.clone();
    let builder = WebviewBuilder::new(label, WebviewUrl::External(initial))
        .incognito(true)
        .focused(false)
        .accept_first_mouse(true)
        .on_navigation(move |url| same_site(&origin, url) && route.current())
        .on_page_load(move |_, payload| {
            let current = load_route.upgrade().is_some_and(|route| route.current());
            let loading = matches!(payload.event(), tauri::webview::PageLoadEvent::Started);
            if let Some(load) = preview_load(&id, current, &load_origin, payload.url(), loading) {
                let _ = app.emit_to(
                    tauri::EventTarget::webview(&owner),
                    "misty://preview-load",
                    load,
                );
            }
        })
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false);
    // Never display before the requesting pane has checked its current owner
    // and reconciled the bounds. Unmounted or stale requests remain offscreen.
    let window = caller.window();
    let _creating = super::super::creation_guard::Creating::enter();
    let view = window
        .add_child(builder, PARKED_POSITION, LogicalSize::new(1., 1.))
        .map_err(|_| UNAVAILABLE.to_owned())?;
    if let Err(error) = apply_macos_webview_theme(&view) {
        let _ = view.close();
        return Err(error);
    }
    shortcuts::bind(&view, keys);
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub(super) async fn create(
    _caller: Webview,
    _app: AppHandle,
    _request: BrowserWebviewCreateRequest,
) -> Result<(), String> {
    Err(UNAVAILABLE.into())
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
    fn preview_load_reports_are_scoped_and_never_include_a_url() {
        let page = request("http://localhost:3000");
        let origin = checked_origin(&page).unwrap().origin();
        let url = Url::parse("http://localhost:3000/private?q=private#private").unwrap();
        for loading in [true, false] {
            let event = preview_load(&page.id, true, &origin, &url, loading).unwrap();
            assert_eq!(
                serde_json::to_value(event).unwrap(),
                json!({"id": page.id, "loading": loading})
            );
        }
        assert!(preview_load(&page.id, false, &origin, &url, true).is_none());
        for foreign in [
            "https://localhost:3000",
            "http://localhost:3001",
            "http://user@localhost:3000",
            "about:blank",
        ] {
            assert!(
                preview_load(&page.id, true, &origin, &Url::parse(foreign).unwrap(), true)
                    .is_none()
            );
        }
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
}
