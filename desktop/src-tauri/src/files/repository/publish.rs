//! Only a person can review a new remote for their own linked checkout. Do not retry creation or
//! replace it after a partial result.
use super::{commands, write_guard::CheckoutWrite};
use crate::{
    app::runtime::MistyRuntime,
    browser::{app_windows, profiles},
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{Manager, Runtime, Webview};
mod checkout;
mod provider;
#[cfg(test)]
mod tests;

const CHANGED: &str = "The checkout, signed-in account or window changed. Review publishing again.";
const INVALID: &str = "Choose a valid repository name and a new remote.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Github,
    Gitlab,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    Private,
    Public,
}
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Ssh,
    Https,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Review {
    provider: Provider,
    host: String,
    viewer: String,
    branch: String,
    head: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Status {
    Unconfirmed,
    Created,
    RemoteAdded,
    Pushed,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    url: String,
    remote_url: String,
    remote_name: String,
    branch: String,
    status: Status,
}

fn valid_slug(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && !s.starts_with(['.', '-'])
        && !s.ends_with('.')
        && !s.contains("..")
        && !s.to_ascii_lowercase().ends_with(".git")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}
fn valid_remote(s: &str) -> bool {
    s.len() <= 63
        && s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

#[derive(Deserialize)]
struct Memberships {
    spaces: Vec<Membership>,
}
#[derive(Deserialize)]
struct Membership {
    id: String,
    #[serde(default)]
    owner_user_id: String,
    #[serde(default)]
    role: String,
}

impl Memberships {
    fn allows(&self, id: &str, account: &str) -> bool {
        if id.is_empty() || account.is_empty() {
            return false;
        }
        let mut matches = self.spaces.iter().filter(|s| s.id == id);
        matches.next().is_some_and(|s| {
            s.owner_user_id == account
                || !s.role.trim().is_empty()
                || !s.owner_user_id.trim().is_empty()
        }) && matches.next().is_none()
    }
}

struct Context {
    account: String,
    folder: String,
    window: app_windows::WindowState,
    server: String,
    epoch: u64,
}
impl Context {
    fn new(
        account: String,
        folder: String,
        profile: String,
        window_id: String,
        space_id: String,
    ) -> Self {
        Self {
            account,
            folder,
            window: app_windows::WindowState {
                profile,
                window_id,
                space: Some(space_id),
            },
            server: app_windows::current_scope(),
            epoch: profiles::account_epoch(),
        }
    }
    fn active(&self, label: &str) -> bool {
        self.epoch == profiles::account_epoch()
            && self.server == app_windows::current_scope()
            && self
                .server
                .split_once('|')
                .is_some_and(|(_, id)| id == self.account)
            && app_windows::valid_key(&self.account)
            && self
                .window
                .space
                .as_deref()
                .is_some_and(|key| key != "none" && app_windows::valid_key(key))
            && app_windows::window_state(label).as_ref() == Some(&self.window)
    }
    async fn root<R: Runtime>(&self, view: &Webview<R>) -> Result<PathBuf, String> {
        if !self.active(view.label()) {
            return Err(CHANGED.into());
        }
        let path = crate::project::workspace_folder(view, &self.account, &self.folder).await?;
        let protected = commands::protected(&view.app_handle().state::<MistyRuntime>());
        if !self.active(view.label())
            || protected
                .iter()
                .any(|p| path.starts_with(p) || p.starts_with(&path))
        {
            return Err(CHANGED.into());
        }
        Ok(path)
    }
    async fn require<R: Runtime>(&self, view: &Webview<R>, path: &Path) -> Result<(), String> {
        if self.root(view).await? != path {
            return Err(CHANGED.into());
        }
        Ok(())
    }
    // Confirm the active Space belongs to the signed-in account's memberships
    // before publishing. No path, repository name or Git data is sent.
    async fn verify_space_membership(&self) -> Result<(), String> {
        const DENIED: &str = "Open this checkout in a Space you belong to and refresh.";
        #[cfg(not(test))]
        let memberships: Memberships = {
            let server = crate::server_api::active_for_scope(&self.server)?;
            server
                .json(reqwest::Method::GET, "/spaces", None)
                .await
                .map_err(|_| DENIED)?
        };
        #[cfg(test)]
        let memberships = Memberships {
            spaces: vec![Membership {
                id: "mine".into(),
                owner_user_id: "local-user".into(),
                role: "owner".into(),
            }],
        };
        if !memberships.allows(self.window.space.as_deref().ok_or(DENIED)?, &self.account) {
            return Err(DENIED.into());
        }
        Ok(())
    }

    async fn review<R: Runtime>(
        &self,
        view: &Webview<R>,
        provider: Provider,
        root: &Path,
    ) -> Result<Review, String> {
        let (branch, head) = checkout::inspect(root)?;
        self.verify_space_membership().await?;
        self.require(view, root).await?;
        let viewer = provider.viewer().await?;
        self.require(view, root).await?;
        if checkout::inspect(root)? != (branch.clone(), head.clone()) {
            return Err(CHANGED.into());
        }
        Ok(Review {
            provider,
            host: provider.host().to_owned(),
            viewer,
            branch,
            head,
        })
    }
}

#[tauri::command]
pub async fn repo_publish_host<R: Runtime>(
    webview: Webview<R>,
    account: String,
    folder: String,
    profile: String,
    window_id: String,
    space_id: String,
    provider: Provider,
) -> Result<Review, String> {
    let context = Context::new(account, folder, profile, window_id, space_id);
    let root = context.root(&webview).await?;
    context.review(&webview, provider, &root).await
}

#[tauri::command]
pub async fn repo_publish_repository<R: Runtime>(
    webview: Webview<R>,
    account: String,
    folder: String,
    profile: String,
    window_id: String,
    space_id: String,
    expected: Review,
    name: String,
    visibility: Visibility,
    protocol: Protocol,
    remote_name: String,
) -> Result<Receipt, String> {
    if !valid_slug(&name) || !valid_remote(&remote_name) {
        return Err(INVALID.into());
    }
    let context = Context::new(account, folder, profile, window_id, space_id);
    let root = context.root(&webview).await?;
    let _write = CheckoutWrite::acquire(&root)?;
    let review = context.review(&webview, expected.provider, &root).await?;
    if review != expected {
        return Err(CHANGED.into());
    }
    let slug = format!("{}/{name}", review.viewer);
    let url = format!("https://{}/{slug}", review.host);
    let remote_url = match protocol {
        Protocol::Https => format!("{url}.git"),
        Protocol::Ssh => format!("git@{}:{slug}.git", review.host),
    };
    let mut receipt = Receipt {
        url,
        remote_url,
        remote_name,
        branch: review.branch.clone(),
        status: Status::Unconfirmed,
    };
    if !review.create_remote(&name, visibility).await {
        return Ok(receipt);
    }
    receipt.status = Status::Created;
    if context.require(&webview, &root).await.is_err()
        || checkout::attach(
            &root,
            &review.branch,
            review.head.as_deref(),
            &receipt.remote_name,
            &receipt.remote_url,
        )
        .is_err()
    {
        return Ok(receipt);
    }
    receipt.status = Status::RemoteAdded;
    let Some(head) = review.head else {
        return Ok(receipt);
    };
    if context.require(&webview, &root).await.is_err()
        || review.provider.viewer().await.as_ref() != Ok(&review.viewer)
        || context.require(&webview, &root).await.is_err()
    {
        return Ok(receipt);
    }
    let (alias, url) = (receipt.remote_name.clone(), receipt.remote_url.clone());
    let result = tokio::task::spawn_blocking(move || {
        checkout::push(&root, &review.branch, &head, &alias, &url)
    })
    .await;
    if matches!(result, Ok(Ok(()))) {
        receipt.status = Status::Pushed;
    }
    Ok(receipt)
}
