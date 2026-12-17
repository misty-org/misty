//! Adapted from T3 Code githubStackActions.ts and pullRequestStack.ts.
//! MIT © 2026 T3 Tools Inc. See NOTICE. No recursive local branch updates.
use super::*;
use crate::repository::write_guard::CheckoutWrite;
use std::path::PathBuf;
use tauri::Runtime;

mod auto;
mod hydrate;
mod merge;
mod rebase;
pub(crate) use auto::*;
pub(crate) use rebase::*;
#[cfg(test)]
mod tests;
mod wire;
#[cfg(test)]
use tests::{listing, request};

const CHANGED: &str = "This pull request or stack changed. Refresh the review.";
const STACK_ONLY: &str =
    "This pull request belongs to a GitHub stack. Review its layers before merging.";
const UNCONFIRMED: &str =
    "Couldn’t confirm the stack merge. Check GitHub before starting another merge.";

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Target {
    pub(in crate::repository) account: String,
    pub(in crate::repository) folder: String,
    pub(in crate::repository) remote: String,
    pub(in crate::repository) number: u64,
    pub(in crate::repository) url: String,
    pub(in crate::repository) head_sha: String,
}
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Layer {
    number: u64,
    title: String,
    head_branch: String,
    head_sha: String,
    state: String,
    is_draft: bool,
}
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Stack {
    viewer: String,
    number: u64,
    base: String,
    layers: Vec<Layer>,
}

struct Snapshot {
    head: String,
    stack: Option<Stack>,
    node: Option<String>,
    armed: Option<bool>,
}

async fn scope<R: Runtime>(
    view: &tauri::Webview<R>,
    t: &Target,
) -> Result<(PathBuf, String), String> {
    if !wire::valid_head(&t.head_sha) {
        return Err(CHANGED.into());
    }
    let root = crate::project::workspace_folder(view, &t.account, &t.folder).await?;
    let key = origin(&root, Some(&t.remote))?;
    if !key.starts_with("github.com/") {
        return Err(CHANGED.into());
    }
    verify_identity(&key, Kind::Prs, t.number, &t.url)?;
    Ok((root, key))
}

#[cfg(not(test))]
async fn request(path: &str, write: Option<Vec<u8>>) -> Result<Value, &'static str> {
    let mut args = vec!["api", "--hostname", "github.com", path];
    if write.is_some() {
        args.extend(["--method", "PUT", "--input", "-"])
    }
    let raw = cli_with_input("gh", &args, &neutral_dir()?, write).await?;
    serde_json::from_str(&raw).map_err(|_| UNAVAILABLE)
}
#[cfg(not(test))]
async fn listing(path: &str) -> Result<Value, &'static str> {
    let output = provider_output(
        "gh",
        &["api", "--hostname", "github.com", "--include", path],
        &neutral_dir()?,
        None,
    )
    .await?;
    wire::response(output.status.success(), &output.stdout)
}

async fn inspect(key: &str, n: u64, expected: Option<&str>) -> Result<Snapshot, &'static str> {
    let repo = key.strip_prefix("github.com/").ok_or(CHANGED)?;
    if !(1..=9007199254740991).contains(&n) {
        return Err(CHANGED);
    }
    let item = format!("repos/{repo}/pulls/{n}");
    let url = format!("repos/{repo}/stacks?pull_request={n}");
    let (pr, mut rows) = tokio::try_join!(request(&item, None), listing(&url))?;
    let head = wire::validate_pr(&pr, key, n, expected)?;
    let stack = if rows.as_array().is_some_and(Vec::is_empty) {
        None
    } else {
        hydrate::complete(&mut rows, key, n, &pr).await?;
        wire::decode(&rows, n, &head, &request("user", None).await?)?
    };
    let node = pr["node_id"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))
        .map(str::to_owned);
    let armed = match pr.get("auto_merge") {
        Some(Value::Null) => Some(false),
        Some(Value::Object(_)) => Some(true),
        _ => None,
    };
    Ok(Snapshot {
        head,
        stack,
        node,
        armed,
    })
}

#[tauri::command]
pub async fn repo_pr_stack_read<R: Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
) -> Result<Option<Stack>, String> {
    let before = scope(&webview, &target).await?;
    let current = inspect(&before.1, target.number, Some(&target.head_sha)).await?;
    if scope(&webview, &target).await? != before {
        return Err(CHANGED.into());
    }
    Ok(current.stack)
}

#[tauri::command]
pub async fn repo_pr_stack_merge<R: Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
    expected: Stack,
    method: String,
) -> Result<String, String> {
    let before = scope(&webview, &target).await?;
    let _guard = CheckoutWrite::acquire(&before.0)?;
    let current = inspect(&before.1, target.number, Some(&target.head_sha)).await?;
    let body = merge::approved(&current, &target, &expected, &method)?;
    if scope(&webview, &target).await? != before {
        return Err(CHANGED.into());
    }
    let repo = before.1.strip_prefix("github.com/").ok_or(CHANGED)?;
    let endpoint = format!("repos/{repo}/pulls/{}/merge-async", target.number);
    let mut receipt = request(&endpoint, Some(body))
        .await
        .map_err(|_| UNCONFIRMED)?;
    // Only read after the single PUT. A lost receipt must never cause replay.
    for pause in [1, 2, 4, 8] {
        let Some(uuid) = merge::poll(&receipt)? else {
            break;
        };
        tokio::time::sleep(Duration::from_secs(pause)).await;
        if scope(&webview, &target).await? != before {
            return Err(UNCONFIRMED.into());
        }
        receipt = request(&format!("{endpoint}/{uuid}"), None)
            .await
            .map_err(|_| UNCONFIRMED)?;
    }
    merge::outcome(&receipt)
        .map(str::to_owned)
        .map_err(str::to_owned)
}

pub(in crate::repository) enum SingleAction<'a> {
    Merge { auto: bool, method: Option<&'a str> },
    DisableAuto,
}

// Even older renderer callers must recheck stack membership, since a PR
// can join a stack between opening an ordinary merge dialog and confirming it.
pub(in crate::repository) async fn single<R: Runtime>(
    view: &tauri::Webview<R>,
    target: Option<Target>,
    folder: &str,
    n: u64,
    action: SingleAction<'_>,
    head: Option<&str>,
) -> Result<Option<String>, String> {
    let path = Path::new(folder).canonicalize().map_err(|_| CHANGED)?;
    let actual = git2::Repository::discover(&path).ok().and_then(|repo| {
        let remote = repo.find_remote("origin").ok()?;
        remote_key(remote.url()?)
    });
    let key = actual.ok_or(CHANGED)?;
    if !key.starts_with("github.com/") {
        if target.is_some() {
            return Err(CHANGED.into());
        }
        return Ok(None);
    };
    let _guard = CheckoutWrite::acquire(&path)?;
    let account =
        crate::agents::run_control::windows::account_of_window(view.label()).ok_or(CHANGED)?;
    if let Some(t) = target.as_ref() {
        if t.folder != folder
            || t.number != n
            || head != Some(t.head_sha.as_str())
            || scope(view, t).await? != (path.clone(), key.clone())
        {
            return Err(CHANGED.into());
        }
    }
    let check = || async {
        let linked = crate::project::workspace_folder(view, &account, folder).await?;
        if linked != path || origin(&path, None)? != key {
            return Err::<(), String>(CHANGED.into());
        }
        Ok(())
    };
    check().await?;
    let current = inspect(&key, n, head).await?;
    if current.stack.is_some() {
        return Err(STACK_ONLY.into());
    }
    check().await?;
    let num = n.to_string();
    let mut args = match action {
        SingleAction::Merge { auto, method } => {
            crate::repository::review::merge_args(&num, auto, method, Some(&current.head))?
        }
        SingleAction::DisableAuto => vec!["pr", "merge", &num, "--disable-auto"],
    };
    args.extend(["--repo", &key]);
    #[cfg(test)]
    let raw = tests::single_request(&args)?;
    #[cfg(not(test))]
    let raw = cli("gh", &args, &neutral_dir()?).await?;
    Ok(Some(raw))
}
