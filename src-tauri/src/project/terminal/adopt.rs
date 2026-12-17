use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};

use tauri::Manager as _;

use super::access::require_tui_project;
use super::{linked_path, lock, scoped, tracked, workspace_agent, KeptTerminal, ModeOwner, Tracked, Utf8Stream};

#[derive(Clone)]
pub(super) struct AdoptableTerminal {
    pub(super) account: String,
    pub(super) folder: PathBuf,
    pub(super) title: Option<String>,
    pub(super) seq: u64,
}

static ADOPTABLE: LazyLock<Mutex<HashMap<String, AdoptableTerminal>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(super) fn pool() -> MutexGuard<'static, HashMap<String, AdoptableTerminal>> {
    lock(&ADOPTABLE)
}

pub(crate) fn record_adoptable(account: &str, terminals: &[protocol::TerminalInfo]) {
    let existing: HashSet<String> = tracked().keys().cloned().collect();
    let mut slot = pool();
    slot.clear();
    if account.is_empty() {
        return;
    }
    for info in terminals {
        if !info.running || info.account.as_deref() != Some(account) || existing.contains(&info.id) {
            continue;
        }
        slot.insert(
            info.id.clone(),
            AdoptableTerminal {
                account: account.to_owned(),
                folder: info.folder.clone(),
                title: info.title.clone(),
                seq: info.seq,
            },
        );
    }
}

pub(super) fn take_and_track(
    id: &str,
    window: &str,
    account: &str,
    folder: &Path,
    mode: &Option<ModeOwner>,
    tui: bool,
) -> bool {
    if account.is_empty() {
        return false;
    }
    let candidate = {
        let mut slot = pool();
        let matches = slot
            .get(id)
            .is_some_and(|entry| entry.account == account && entry.folder == folder);
        if matches {
            slot.remove(id)
        } else {
            None
        }
    };
    let Some(entry) = candidate else {
        return false;
    };
    tracked().insert(
        id.to_owned(),
        Tracked {
            window: window.to_owned(),
            account: account.to_owned(),
            folder: folder.to_path_buf(),
            mode: mode.clone(),
            expected: entry.seq,
            text: Utf8Stream::default(),
            catching_up: true,
            tui_detached: tui,
        },
    );
    true
}

pub(super) fn filter_unscoped_for_account(
    terminals: Vec<protocol::TerminalInfo>,
    current_account: Option<&str>,
) -> Vec<KeptTerminal> {
    let held = tracked();
    terminals
        .into_iter()
        .filter(|terminal| {
            !scoped(&terminal.id)
                && current_account
                    .is_some_and(|a| !a.is_empty() && terminal.account.as_deref() == Some(a))
        })
        .map(|terminal| KeptTerminal {
            shown: held.contains_key(&terminal.id),
            id: terminal.id,
            folder: terminal.folder.to_string_lossy().into_owned(),
            title: terminal.title,
            running: terminal.running,
        })
        .collect()
}

pub(super) async fn claim_global_list<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    owner: &ModeOwner,
    kept: &mut Vec<KeptTerminal>,
) {
    if owner.3.as_deref() != Some("global") || owner.0.is_empty() {
        return;
    }
    let candidates: Vec<(String, AdoptableTerminal)> = {
        let held_ids: HashSet<String> = tracked().keys().cloned().collect();
        pool()
            .iter()
            .filter(|(id, entry)| scoped(id) && entry.account == owner.0 && !held_ids.contains(*id))
            .map(|(id, entry)| (id.clone(), entry.clone()))
            .collect()
    };
    for (id, entry) in candidates {
        let folder_ok = if protocol::valid_agent_terminal_id(&id) {
            workspace_agent::verify_folder(webview, owner, &entry.folder)
                .await
                .is_ok()
        } else if protocol::private_terminal_id(&id) {
            require_tui_project(webview, owner, &entry.folder)
                .await
                .is_ok()
        } else if entry.folder.as_os_str().is_empty() {
            false
        } else {
            linked_path(
                webview.app_handle(),
                &owner.0,
                &entry.folder.to_string_lossy(),
            )
            .await
            .ok()
            .as_deref()
                == Some(entry.folder.as_path())
        };
        if !folder_ok || pool().remove(&id).is_none() {
            continue;
        }
        let tui_detached = id.starts_with(protocol::TUI_PREFIX);
        tracked().insert(
            id.clone(),
            Tracked {
                window: webview.label().to_string(),
                account: owner.0.clone(),
                folder: entry.folder.clone(),
                mode: Some(owner.clone()),
                expected: entry.seq,
                text: Utf8Stream::default(),
                catching_up: true,
                tui_detached,
            },
        );
        kept.push(KeptTerminal {
            id,
            folder: entry.folder.to_string_lossy().into_owned(),
            title: entry.title,
            running: true,
            shown: !tui_detached,
        });
    }
}

pub(super) fn clear() {
    pool().clear();
}
