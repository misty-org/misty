use crate::browser::*;
use ::files::fs;

pub(crate) mod control;
#[cfg(target_os = "macos")]
pub(crate) mod macos;
#[cfg(windows)]
pub(crate) mod webview2_operations;

pub(in crate::browser) fn download_ended(
    app: &AppHandle,
    state: &BrowserSessionState,
    tab_id: &str,
    url: &Url,
    path: Option<&Path>,
    success: bool,
) {
    if let control::Settled::Held = control::settle(tab_id, url.as_str()) {
        return;
    }
    let record = finish_download(state, tab_id, url, path, success);
    if record.success {
        let _ = app.asset_protocol_scope().allow_file(&record.path);
    }
    let _ = app.emit_to(
        browser_owner_label(app, tab_id),
        "misty://browser-download",
        record,
    );
}

pub(in crate::browser) fn finish_download(
    state: &BrowserSessionState,
    tab_id: &str,
    url: &Url,
    path: Option<&Path>,
    success: bool,
) -> BrowserDownload {
    let pending = {
        let sessions = state
            .sessions
            .lock()
            .expect("browser session mutex poisoned");
        let matches = sessions
            .get(tab_id)
            .map(|session| {
                session
                    .downloads
                    .iter()
                    .filter(|item| {
                        item.url == url.as_str()
                            && item.state == "requested"
                            && path.is_none_or(|path| Path::new(&item.path) == path)
                    })
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if matches.len() == 1 {
            matches.into_iter().next()
        } else {
            None
        }
    };
    let resolved_path = pending.as_ref().map(|item| Path::new(&item.path));
    let success = success
        && resolved_path.is_some_and(|path| fs::metadata(path).is_ok_and(|meta| meta.is_file()));
    let file = if success {
        resolved_path
            .and_then(|path| crate::browser::agent_pages::task_files::fingerprint(path).ok())
    } else {
        None
    };
    let mut sessions = state
        .sessions
        .lock()
        .expect("browser session mutex poisoned");
    let session = sessions.entry(tab_id.to_owned()).or_default();
    let path_text = resolved_path
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    let existing = session.downloads.iter_mut().rev().find(|item| {
        pending
            .as_ref()
            .is_some_and(|pending| item.download_id == pending.download_id)
            && item.state == "requested"
    });
    let record = if let Some(item) = existing {
        item.path = path_text.clone();
        item.state = if success { "finished" } else { "failed" }.to_owned();
        item.success = success;
        item.file = file;
        if !success {
            item.error = Some("The native WebView reported that the download failed.".to_owned());
        }
        item.clone()
    } else {
        BrowserDownload {
            download_id: format!("download-{}", uuid::Uuid::new_v4()),
            tab_id: tab_id.to_owned(),
            url: url.to_string(),
            path: path_text.clone(),
            state: if success { "finished" } else { "failed" }.to_owned(),
            success,
            initiator: "human".to_owned(),
            agent_id: None,
            grant_id: None,
            task_id: None,
            file: None,
            error: (!success)
                .then(|| "The native WebView reported that the download failed.".to_owned()),
        }
    };
    drop(sessions);
    if let Ok(mut reserved) = state.reserved_downloads.lock() {
        if !path_text.is_empty() {
            reserved.remove(Path::new(&path_text));
        }
    }
    record
}

#[cfg(test)]
#[path = "downloads_tests.rs"]
mod tests;
