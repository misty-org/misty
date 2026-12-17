use crate::browser::app_windows;
use crate::browser::*;

mod events;
mod preview;
pub(in crate::browser) mod private_profiles;
#[cfg(target_os = "macos")]
pub(in crate::browser) use preview::shortcuts::{
    can_find as can_find_preview, forward as forward_preview_command,
};
pub use private_profiles::*;
mod setup;
use events::{new_window, page_load};
use setup::{adopt_existing, record_request};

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
    if private || has_custom_store {
        crate::project::person_window(&caller)?;
    }
    let owner = caller.window().label().to_owned();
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
    let store_identifier = webkit_store_identifier(store_id.as_deref())?;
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
        if private { None } else { store_id.clone() },
        &profile,
    )?;
    let shortcut_token = shortcut_token_for(&state, &request.id)?;
    if let Some(webview) = app.get_webview(&label) {
        if private {
            return Err("Profile pages cannot be adopted.".into());
        }
        return adopt_existing(&app, &state, webview, &request, position, size);
    }

    let page_app = app.clone();
    let page_id = request.id.clone();
    let title_app = app.clone();
    let title_id = request.id.clone();
    let popup_app = app.clone();
    let popup_id = request.id.clone();
    let download_app = app.clone();
    let download_id = request.id.clone();
    let initial_url = external_url(&request.url)?;
    let builder = WebviewBuilder::new(label, WebviewUrl::External(initial_url.clone()))
        .background_throttling(BackgroundThrottlingPolicy::Disabled);
    let builder = if let Some(binding) = &request.private_profile {
        private_profiles::configure(&app, &owner, binding, builder.incognito(true)).await?
    } else {
        with_store_data(builder, &app, store_id.as_deref())?
            .data_store_identifier(store_identifier)
            .incognito(is_agent_page(&request.id))
    };
    #[cfg(windows)]
    let builder = builder.general_autofill_enabled(false);
    let builder = if let Some(user_agent) = native_macos_safari_user_agent() {
        builder.user_agent(&user_agent)
    } else {
        builder
    };
    let initial_bindings = crate::browser::input::shortcuts::current_shortcut_bindings(&state);
    let builder = builder
        .focused(false)
        .accept_first_mouse(true)
        .initialization_script(browser_viewport_script(
            &shortcut_token,
            renderer(caller.window().label()).tracking,
            &initial_bindings,
        ))
        .initialization_script(browser_status_script(&shortcut_token))
        .initialization_script(web_api::page_script())
        .initialization_script(misty_page_runtime::PAGE);
    let builder = if !private && is_agent_page(&request.id) {
        builder.initialization_script(misty_page_runtime::WEBMCP)
    } else {
        builder
    };
    let builder = if !private && !is_agent_page(&request.id) {
        crate::plugins::browser_ext::scripts_for_url(initial_url.as_str(), "document_start")
            .into_iter()
            .fold(builder, |b, script| b.initialization_script(script))
    } else {
        builder
    };
    let builder = builder
        .on_navigation(move |url| external_url(url.as_str()).is_ok())
        .on_new_window(move |url, features| {
            if private {
                NewWindowResponse::Deny
            } else {
                new_window(&popup_app, &popup_id, url, features)
            }
        })
        .on_page_load(move |webview, payload| {
            page_load(&page_app, &page_id, webview, payload);
        })
        .on_document_title_changed(move |webview, title| {
            let _ = title_app.emit_to(
                browser_owner_label(&title_app, &title_id).as_str(),
                "misty://browser-title",
                BrowserTitleEvent {
                    id: title_id.clone(),
                    title,
                },
            );
            request_browser_favicon(&webview, &title_app, &title_id);
        })
        .on_download(move |_webview, event| {
            handle_download_event(&download_app, &download_id, event)
        });
    #[cfg(windows)]
    let initial_position = {
        hold_until_first_paint(&app, &request.id);
        PARKED_POSITION
    };
    #[cfg(not(windows))]
    let initial_position = position;
    let created = {
        let _creating = super::creation_guard::Creating::enter();
        window.add_child(builder, initial_position, size)
    };
    let webview = match created {
        Ok(webview) => webview,
        Err(error) => {
            release_first_paint(&app, &request.id);
            return Err(error.to_string());
        }
    };
    #[cfg(target_os = "macos")]
    crate::browser::pages::first_paint::clear_canvas_until_drawn(&webview);
    crate::browser::web_api_link::host_messages::install(&webview)?;
    if !private {
        crate::browser::agent_pages::frames::install(&webview)?;
    }
    crate::browser::page_media::install(&webview)?;
    crate::browser::file_inputs::install(&webview)?;
    #[cfg(target_os = "macos")]
    crate::browser::pages::url_observer::install(&app, &webview, &request.id)?;
    #[cfg(windows)]
    crate::browser::pages::process_ended::watch_page_process(&webview);
    #[cfg(windows)]
    watch_page_focus(&webview, &request.id);
    #[cfg(windows)]
    crate::browser::app_windows::windows::focus::watch(&webview);
    #[cfg(windows)]
    crate::browser::menus::engine_menu::install(&webview, false);
    #[cfg(target_os = "macos")]
    crate::browser::history_downloads::downloads::macos::install(&webview)?;
    #[cfg(windows)]
    crate::browser::history_downloads::downloads::webview2_operations::install(&webview)?;
    configure_browser_frame_rate(&webview)?;
    apply_macos_webview_theme(&webview)?;
    configure_browser_webview(&webview, request.native_live_resize)?;
    apply_shortcuts(&webview, &state)?;
    set_webview_bounds_if_changed(&app, &webview, position, size)?;
    present_macos_webview(&webview)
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
