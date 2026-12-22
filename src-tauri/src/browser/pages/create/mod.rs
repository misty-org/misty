use crate::browser::app_windows;
use crate::browser::*;

mod preview;
pub(in crate::browser) mod private_profiles;
#[cfg(target_os = "macos")]
pub(in crate::browser) use preview::shortcuts::{
    can_find as can_find_preview, forward as forward_preview_command,
};
pub use private_profiles::*;
mod setup;
use setup::record_request;

fn resolve_requested_store_id(
    requested: Option<&str>,
    default_store: Option<String>,
    is_person: bool,
    is_agent: bool,
    is_private: bool,
) -> Result<Option<String>, String> {
    let Some(raw) = requested.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(default_store);
    };
    if !is_person {
        return Err("Only Misty's own window can select a persistent browser profile.".into());
    }
    if is_agent {
        return Err("Agent browser pages cannot attach to a persistent browser profile.".into());
    }
    if is_private {
        return Err("Private browser profiles cannot specify a persistent store.".into());
    }
    if raw.len() != 64 || !raw.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err("Browser profile store identifier must be 64 lowercase hex characters.".into());
    }
    webkit_store_identifier(Some(raw))?;
    Ok(Some(raw.to_owned()))
}

#[tauri::command]
pub async fn browser_webview_create(
    caller: Webview,
    app: AppHandle,
    state: State<'_, BrowserSessionState>,
    request: BrowserWebviewCreateRequest,
) -> Result<(), String> {
    private_profiles::verify(&request)?;
    let private = request.private_profile.is_some();
    let has_custom_store = request
        .store_id
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    if let Some(id) = request.private_tabs.as_deref() {
        let fresh = uuid::Uuid::parse_str(id).is_ok_and(|value| value.to_string() == id);
        if !fresh
            || private
            || has_custom_store
            || is_agent_page(&request.id)
            || request.local_preview.is_some()
        {
            return Err("This private tab can't open.".into());
        }
    }
    if private
        || has_custom_store
        || request.person_store.is_some()
        || request.private_tabs.is_some()
    {
        crate::project::person_window(&caller)?;
    }
    let owner = caller.window().label().to_owned();
    let started = crate::browser::cef_bridge::window_start(&owner);
    let profile =
        app_windows::profile_for_owner(&owner).ok_or("Only a profile's window can open pages.")?;
    if request.local_preview.is_some() || request.id.starts_with("preview-") {
        if has_custom_store {
            return Err("Local preview pages cannot specify a persistent browser profile.".into());
        }
        return preview::create(caller, app, request).await;
    }
    let page_store = crate::browser::profiles::page_store(&profile).await?;
    let store_id = resolve_requested_store_id(
        request.store_id.as_deref(),
        page_store.store.clone(),
        !has_custom_store || crate::project::person_window(&caller).is_ok(),
        is_agent_page(&request.id),
        private,
    )?;
    external_url(&request.url)?;
    remember_main_macos_webview(&app, caller.window().label())?;
    let label = webview_label(&request.id)?;
    let (position, size) = logical_bounds(request.x, request.y, request.width, request.height);
    let position = if request.parked {
        PARKED_POSITION
    } else {
        position
    };
    let window = caller.window();
    if app.get_webview(&label).is_some() {
        if private {
            return Err("Profile pages cannot be adopted.".into());
        }
        let sessions = state
            .sessions
            .lock()
            .map_err(|_| "Browser state is unavailable.")?;
        if let Some(session) = sessions.get(&request.id) {
            if store_id.is_some() && session.store_id != store_id {
                return Err(
                    "browser_profile_changed: reopen the target in its intended profile".into(),
                );
            }
        }
    }
    if let Some(binding) = &request.private_profile {
        private_profiles::reserve(&state, &request, binding)?;
    } else {
        register_session(&state, &request.id, &request.scope_id)?;
    }
    record_request(
        &state,
        &request,
        if private || request.private_tabs.is_some() {
            None
        } else {
            store_id.clone()
        },
        &profile,
        &owner,
    )?;
    if has_custom_store {
        if let Some((chromium, store)) =
            misty_cef::CefBrowserManager::global().zip(store_id.as_deref())
        {
            let _ = chromium.extensions.set_owner(store);
        }
    }
    let cef_bounds = misty_cef::tab::TabBounds {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    };
    let agent = is_agent_page(&request.id);
    let cef_profile_id = if let Some(id) = &request.private_tabs {
        format!("{}{id}", misty_cef::profile::PRIVATE_TABS)
    } else if private {
        format!("private-{}", request.id)
    } else if agent {
        crate::browser::signins::agents_profile(request.person_store.as_deref())
    } else {
        request
            .store_id
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "default".to_owned())
    };
    if agent && !private {
        let url = external_url(&request.url)?;
        crate::browser::signins::prepare(&app, request.person_store.as_deref(), &url).await;
    }
    let created = crate::browser::cef_bridge::create_tab(
        &app,
        window,
        misty_cef::tab::TabCreateSpec {
            id: request.id.clone(),
            url: request.url.clone(),
            profile_id: cef_profile_id,
            bounds: cef_bounds,
            scope_id: request.scope_id.clone(),
            headless: request.parked,
            is_agent_tab: agent,
            start_script: if agent && !private {
                crate::browser::agent_pages::page::start_script()
            } else if !agent {
                include_str!("../../webstore_page.js").to_owned()
            } else {
                String::new()
            },
        },
    )
    .await?;
    if !created {
        return Err(
            "CEF Chromium framework is not bundled in this binary. Launch Misty via `misty desktop dev` (or `npm run tauri dev`) so Misty.app includes Chromium Embedded Framework.framework."
                .to_owned(),
        );
    }
    if crate::browser::cef_bridge::window_start(&owner) != started {
        close_browser_webview(
            app.clone(),
            app.state::<BrowserSessionState>(),
            BrowserWebviewIdRequest {
                id: request.id.clone(),
            },
        )?;
        return Err("Misty reloaded while this page was opening.".into());
    }
    let _ = app.emit_to(
        &owner,
        "misty://browser-reveal",
        serde_json::json!({ "id": request.id }),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::resolve_requested_store_id;

    #[test]
    fn resolve_requested_store_id_enforces_person_non_agent_non_private_and_hex() {
        let valid = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let default = Some("default-store".to_owned());

        assert_eq!(
            resolve_requested_store_id(None, default.clone(), false, true, true).unwrap(),
            default
        );
        assert_eq!(
            resolve_requested_store_id(Some("   "), default.clone(), false, true, true).unwrap(),
            default
        );
        assert_eq!(
            resolve_requested_store_id(Some(valid), default.clone(), true, false, false).unwrap(),
            Some(valid.to_owned())
        );

        assert!(resolve_requested_store_id(Some(valid), default.clone(), false, false, false).is_err());
        assert!(resolve_requested_store_id(Some(valid), default.clone(), true, true, false).is_err());
        assert!(resolve_requested_store_id(Some(valid), default.clone(), true, false, true).is_err());
        assert!(resolve_requested_store_id(Some("ABCDEF"), default.clone(), true, false, false).is_err());
        assert!(resolve_requested_store_id(
            Some("0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef"),
            default,
            true,
            false,
            false,
        )
        .is_err());
    }
}
