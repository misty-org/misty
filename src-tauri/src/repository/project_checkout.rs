//! T3 ProjectCloneTracker (3230a8a3, MIT © 2026 T3 Tools Inc.).
//! The user chooses the parent or existing checkout in a native folder picker.
//! The renderer supplies no path. Never replace an account's earlier link.
use super::{clones, commands, remote, write_guard::CheckoutWrite};
use crate::agents::run_control::windows::account_of_window;
use crate::app::runtime::MistyRuntime;
use crate::browser::{app_windows, profiles};
use crate::files::pick::{pick_one, Pick};
use serde::Deserialize;

const CHANGED: &str = "Reopen the project in the original account and Space.";
const INVALID: &str = "Choose a GitHub or GitLab project without embedded credentials.";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Request {
    profile: String,
    window_id: String,
    space_id: String,
    url: String,
    existing: bool,
}

fn key(url: &str) -> Option<String> {
    let raw = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("ssh://git@"))
        .or_else(|| url.strip_prefix("git@"))?;
    let (host, path) = if url.starts_with("git@") {
        raw.split_once(':')?
    } else {
        raw.split_once('/')?
    };
    if !matches!(host, "github.com" | "gitlab.com") || url.trim() != url || url.ends_with('/') {
        return None;
    }
    let checked = remote::checked_url(url).ok()?;
    let key = remote::remote_key(&checked)?;
    if key != format!("{host}/{}", path.strip_suffix(".git").unwrap_or(path)) {
        return None;
    }
    let parts = key.split('/').collect::<Vec<_>>();
    if key.len() > 255
        || key.contains("..")
        || parts.len() < 3
        || (host == "github.com" && parts.len() != 3)
        || key.ends_with(".git")
        || parts.iter().any(|part| {
            part.is_empty()
                || part.starts_with(['.', '-'])
                || part.ends_with('.')
                || part.ends_with(".lock")
                || !part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        })
    {
        return None;
    }
    Some(key)
}

impl Request {
    fn matches(
        &self,
        account: &str,
        scope: &str,
        user: &str,
        window: &app_windows::WindowState,
    ) -> bool {
        scope.split_once('|').is_some_and(|(_, id)| id == account)
            && app_windows::valid_key(account)
            && account == user
            && app_windows::valid_key(&self.space_id)
            && self.window_id == window.window_id
            && self.profile == window.profile
            && window.space.as_ref() == Some(&self.space_id)
    }

    fn verify(&self, label: &str, account: &str, epoch: u64) -> Result<(), String> {
        let window = app_windows::window_state(label).ok_or(CHANGED)?;
        let user = account_of_window(label).ok_or(CHANGED)?;
        if !self.matches(account, &app_windows::current_scope(), &user, &window)
            || profiles::account_epoch() != epoch
        {
            return Err(CHANGED.into());
        }
        Ok(())
    }
}

pub(super) async fn pick(
    webview: &tauri::Webview,
    state: &MistyRuntime,
    account: String,
    request: Request,
) -> Result<Option<clones::RepositoryClone>, String> {
    let epoch = profiles::account_epoch();
    let label = webview.label().to_owned();
    request.verify(&label, &account, epoch)?;
    let remote = key(&request.url).ok_or(INVALID)?;
    let name = remote::repository_name(&request.url).ok_or(INVALID)?;
    let title = if request.existing {
        format!("Choose your copy of {name}")
    } else {
        format!("Choose where to clone {name}")
    };
    let Some(folder) = pick_one(webview, Pick::folder(&title)).await? else {
        return Ok(None);
    };
    let (db, protected) = (state.environment.store(), commands::protected(state));
    tokio::task::spawn_blocking(move || {
        request.verify(&label, &account, epoch)?;
        let git = clones::require_git()?;
        let folder = folder
            .canonicalize()
            .map_err(|_| "Choose an available directory.")?;
        let _writer = CheckoutWrite::acquire(&folder)?;
        let path = if request.existing {
            folder
        } else {
            if clones::lookup(&db, &account, &remote)?.is_some() {
                return Err("A copy is already linked. Locate that checkout instead.".into());
            }
            request.verify(&label, &account, epoch)?;
            clones::clone_to(&git, &request.url, &folder, &protected, true)?
        };
        let checked = clones::inspect(&git, &path, &remote, &protected)?;
        // Never hold a sign-out lock over the picker or Git network work.
        let _lifecycle = profiles::browser_lifecycle()
            .try_read()
            .map_err(|_| CHANGED)?;
        request.verify(&label, &account, epoch)?;
        clones::remember_project(&db, &account, &remote, checked).map(Some)
    })
    .await
    .map_err(|_| "Could not finish linking this project.".to_owned())?
}

#[cfg(test)]
#[test]
fn workbench_project_checkout_requires_the_exact_scope_and_safe_remote() {
    let owner = Request {
        profile: "first".into(),
        window_id: "one".into(),
        space_id: "personal-id".into(),
        url: "https://github.com/Org/Repo.git".into(),
        existing: false,
    };
    let window = app_windows::WindowState {
        profile: owner.profile.clone(),
        window_id: owner.window_id.clone(),
        space: Some(owner.space_id.clone()),
    };
    let scope = "https://example.test|account";
    assert!(owner.matches("account", scope, "account", &window));
    assert!(!owner.matches("account", scope, "other", &window));
    assert!(!owner.matches("account", "https://example.test|other", "account", &window));
    for other in [
        app_windows::WindowState {
            profile: "second".into(),
            ..window.clone()
        },
        app_windows::WindowState {
            window_id: "two".into(),
            ..window.clone()
        },
        app_windows::WindowState {
            space: None,
            ..window.clone()
        },
    ] {
        assert!(!owner.matches("account", scope, "account", &other));
    }
    assert_eq!(key(&owner.url).as_deref(), Some("github.com/Org/Repo"));
    assert_eq!(
        key("git@gitlab.com:org/team/project.git").as_deref(),
        Some("gitlab.com/org/team/project")
    );
    for bad in [
        "https://github.com/a//b",
        "https://github.com/org/a/b",
        "git@evil.test:a/b",
        "https://github.com/u/../b",
        "https://user@github.com/a/b",
        "https://github.com/a/-b",
        "https://github.com/a/b?token=z",
        "https://github.com/a/b.git.git",
        "file:///tmp/repo",
    ] {
        assert_eq!(key(bad), None);
    }
}
