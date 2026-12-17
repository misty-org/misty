//! T3 AgentSessionImporter and AgentSessionScanner at 3230a8a3, MIT © 2026 T3 Tools Inc.
//! Read-only, local review. The IPC never accepts an arbitrary transcript path.
use super::{DiscoveredNativeSession, ImportedNativeSession};
use crate::{
    agents::run_control::windows::account_of_window,
    app::runtime::MistyRuntime,
    browser::{app_windows, profiles},
    repository::{clones, commands},
};
use std::path::{Path, PathBuf};
use tauri::Manager;
mod reader;
pub(crate) mod cursor;
#[cfg(test)]
mod tests;
mod transcript;

pub(super) const CHANGED: &str =
    "The session, account or project changed. Refresh the session list.";

#[derive(serde::Serialize)]
pub struct Listing {
    pub version: u8,
    pub sessions: Vec<DiscoveredNativeSession>,
}

#[derive(Default)]
pub(crate) struct ResultSet {
    pub rows: Vec<DiscoveredNativeSession>,
    pub selected: Option<ImportedNativeSession>,
    pub cursor: Option<cursor::Cursor>,
}

#[derive(Clone, serde::Serialize)]
pub(crate) struct Scope {
    pub account: String,
    pub profile: String,
    // A fresh window must pass the same live checkout checks. Its label is
    // not part of the long-lived device-local session reference.
    #[serde(skip)]
    pub window_id: String,
    pub space_id: String,
    pub remote_key: String,
    pub folder: String,
}
impl Scope {
    fn matches(&self, window: &app_windows::WindowState, user: &str, scope: &str) -> bool {
        window.profile == self.profile
            && window.window_id == self.window_id
            && window.space.as_ref() == Some(&self.space_id)
            && app_windows::valid_key(&self.space_id)
            && app_windows::valid_key(&self.account)
            && self.account == user
            && scope
                .split_once('|')
                .is_some_and(|(_, id)| id == self.account)
    }
    pub(crate) fn window(&self, label: &str, epoch: u64, server: &str) -> Result<(), String> {
        if profiles::account_epoch() != epoch
            || app_windows::current_scope() != server
            || !self.matches(
                &app_windows::window_state(label).ok_or(CHANGED)?,
                &account_of_window(label).ok_or(CHANGED)?,
                server,
            )
        {
            return Err(CHANGED.into());
        }
        Ok(())
    }
    async fn checkout<R: tauri::Runtime>(
        &self,
        view: &tauri::Webview<R>,
        epoch: u64,
        server: &str,
    ) -> Result<PathBuf, String> {
        self.window(view.label(), epoch, server)?;
        let path = crate::project::workspace_folder(view, &self.account, &self.folder)
            .await
            .map_err(|_| CHANGED)?;
        let state = view.app_handle().state::<MistyRuntime>();
        let db = state.environment.store();
        let protected = commands::protected(&state);
        let owner = self.clone();
        let checked = tokio::task::spawn_blocking(move || -> Result<PathBuf, String> {
            if clones::lookup(&db, &owner.account, &owner.remote_key)?.as_ref() != Some(&path) {
                return Err(CHANGED.into());
            }
            let git = clones::require_git()?;
            let inspected = clones::inspect(&git, &path, &owner.remote_key, &protected)?;
            if inspected.root != path {
                return Err(CHANGED.into());
            }
            Ok(path)
        })
        .await
        .map_err(|_| CHANGED)?
        .map_err(|_| CHANGED)?;
        self.window(view.label(), epoch, server)?;
        Ok(checked)
    }
    pub(crate) async fn read<R: tauri::Runtime>(
        &self,
        view: &tauri::Webview<R>,
        selection: Option<(String, String)>,
        validate_only: bool,
    ) -> Result<ResultSet, String> {
        if let Some((engine, id)) = &selection {
            if !matches!(engine.as_str(), "claude" | "codex" | "pi")
                || id.len() != 64
                || !id.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(CHANGED.into());
            }
        }
        let epoch = profiles::account_epoch();
        let server = app_windows::current_scope();
        let path = self.checkout(view, epoch, &server).await?;
        if validate_only {
            return Ok(ResultSet::default());
        }
        let scope = self.clone();
        let domain = server.clone();
        let data = tokio::task::spawn_blocking(move || {
            let home = crate::config::support::home_dir();
            reader::scan(
                &scope,
                &domain,
                selection,
                [
                    ("claude", home.join(".claude/projects")),
                    ("codex", home.join(".codex/sessions")),
                    ("pi", home.join(".pi/sessions")),
                ],
            )
        })
        .await
        .map_err(|_| CHANGED)?;
        if self.checkout(view, epoch, &server).await? != path {
            return Err(CHANGED.into());
        }
        Ok(data)
    }

    fn receipt(&self, server: &str, engine: &str, file: &Path, raw: &str) -> Option<String> {
        let identity =
            serde_json::to_vec(&("misty-cli-history-v1", self, server, engine, file.to_str()?))
                .ok()?;
        let mut hash = blake3::Hasher::new();
        hash.update(&identity);
        hash.update(raw.as_bytes());
        Some(hash.finalize().to_hex().to_string())
    }
}
