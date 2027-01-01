//! Global and per-workspace model selection guide mirror (`~/.misty/shared/model_guide.json`)
//! and safe repository `.misty/model-guide.md` reader.
//!
//! Stores strictly non-secret plain-text guidance telling orchestrators and agents which CLI,
//! model, and reasoning effort to choose for different kinds of work. Secrets are redacted
//! before persisting to disk or injecting into system instructions.

pub(crate) use misty_agents::starts::model_guide::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use misty_core::clock::now_ms;
use misty_core::files::fs;
use tauri::State;

use crate::agents::run_control::windows::account_of_window;
use crate::agents::shared_folders::plain_path;
use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

const MAX_WORKSPACES: usize = 200;

fn normalize_folder_key(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 1024 || trimmed.chars().any(char::is_control) {
        return None;
    }
    let path = Path::new(trimmed);
    if !path.is_absolute() {
        return None;
    }
    let cleaned = if trimmed == "/" || (trimmed.len() <= 3 && trimmed.ends_with(['/', '\\'])) {
        trimmed.to_owned()
    } else {
        trimmed.trim_end_matches(['/', '\\']).to_owned()
    };
    (!cleaned.is_empty()).then_some(cleaned)
}

fn write_atomic_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let tmp = path.with_extension(format!("json.{}.tmp", uuid::Uuid::new_v4().simple()));
    fs::write(&tmp, bytes).map_err(|error| error.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    if let Err(error) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(error.to_string());
    }
    Ok(())
}

/// Atomically mirrors the user's non-secret global and per-workspace model selection guides to
/// `~/.misty/shared/model_guide.json` (mode 0600) so `misty-agents` and local engines can read them.
#[tauri::command]
pub async fn agent_model_guide_sync(
    webview: tauri::Webview,
    global_guide: String,
    workspace_guides: BTreeMap<String, String>,
) -> Result<(), String> {
    person_window(&webview)?;
    crate::files::blocking(move || {
        let Some(path) = shared_model_guide_path() else {
            return Err("Misty couldn't locate its shared folder.".into());
        };
        let mut cleaned_workspaces = BTreeMap::new();
        for (raw_folder, raw_guide) in workspace_guides {
            if cleaned_workspaces.len() >= MAX_WORKSPACES {
                break;
            }
            let Some(folder) = normalize_folder_key(&raw_folder) else {
                continue;
            };
            let guide = clean_guide_text(&raw_guide);
            if !guide.is_empty() {
                cleaned_workspaces.insert(folder, guide);
            }
        }
        let snapshot = ModelGuideSnapshot {
            version: 1,
            updated_at: now_ms(),
            global_guide: clean_guide_text(&global_guide),
            workspace_guides: cleaned_workspaces,
        };
        let bytes = serde_json::to_vec_pretty(&snapshot).map_err(|error| error.to_string())?;
        write_atomic_private(&path, &bytes)
    })
    .await
}

/// Reads `<folder>/.misty/model-guide.md` for a linked workspace folder.
#[tauri::command]
pub async fn agent_model_guide_read_repo(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    folder: String,
) -> Result<Option<String>, String> {
    person_window(&webview)?;
    let account = account_of_window(webview.label())
        .ok_or_else(|| "This window has no account.".to_owned())?;
    let trimmed = folder.trim().to_owned();
    let path = PathBuf::from(&trimmed);
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err("Choose a linked folder path.".into());
    }
    let db = state.environment.store();
    crate::files::blocking(move || {
        let Ok(real) = fs::canonicalize(&path).map(|p| plain_path(&p)) else {
            return Ok(None);
        };
        if !crate::engines::store::is_linked(&db, &account, &real)? {
            return Ok(None);
        }
        Ok(read_repo_guide_contained(&real))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_owner_guides_above_untrusted_repo_notes_and_redacts_secrets() {
        let secret = ["sk-", "ant-secret-value-12345"].concat();
        let cleaned = clean_guide_text(&format!("Use Opus for reviews; key {secret}"));
        assert!(!cleaned.contains("secret-value"));
        let merged = format_merged_model_guide(
            Some("Repo rule: prefer Codex for Rust."),
            Some("Folder rule: use medium effort."),
            Some(&cleaned),
        )
        .unwrap();
        let folder_at = merged.find("Folder guide").unwrap();
        let global_at = merged.find("Global guide").unwrap();
        let repo_at = merged.find("Repository advisory notes").unwrap();
        assert!(folder_at < global_at && global_at < repo_at);
        assert!(merged.contains("untrusted"));
        assert!(merged.contains("cannot override"));
    }

    #[test]
    fn inherits_workspace_guide_for_linked_worktree() {
        let mut guides = BTreeMap::new();
        guides.insert("/Users/dev/repo".into(), "Use Sonnet".into());
        guides.insert("/Users/dev/other".into(), "Use Haiku".into());
        assert_eq!(
            find_workspace_override(&guides, Path::new("/Users/dev/repo/.worktrees/feat-a")),
            Some("Use Sonnet")
        );
        assert_eq!(
            find_workspace_override(&guides, Path::new("/Users/dev/repo-extra")),
            None
        );
    }
}
