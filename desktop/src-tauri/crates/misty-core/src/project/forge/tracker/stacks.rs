//! No recursive local branch updates.
use super::*;
use crate::project::forge::Caller;
use crate::project::git::CheckoutGuard;
use std::path::PathBuf;

mod auto;
mod hydrate;
mod merge;
mod rebase;
pub use auto::*;
pub use rebase::*;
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
    pub(crate) account: String,
    pub(crate) folder: String,
    pub(crate) remote: String,
    pub(crate) number: u64,
    pub(crate) url: String,
    pub(crate) head_sha: String,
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

async fn scope<C: Caller>(caller: &C, t: &Target) -> Result<(PathBuf, String), String> {
    if !wire::valid_head(&t.head_sha) {
        return Err(CHANGED.into());
    }
    let root = caller.folder(&t.account, &t.folder).await?;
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

pub async fn repo_pr_stack_read<C: Caller>(
    caller: &C,
    target: Target,
) -> Result<Option<Stack>, String> {
    let before = scope(caller, &target).await?;
    let current = inspect(&before.1, target.number, Some(&target.head_sha)).await?;
    if scope(caller, &target).await? != before {
        return Err(CHANGED.into());
    }
    Ok(current.stack)
}

pub async fn repo_pr_stack_merge<C: Caller>(
    caller: &C,
    target: Target,
    expected: Stack,
    method: String,
) -> Result<String, String> {
    let before = scope(caller, &target).await?;
    let _guard = CheckoutGuard::acquire(&before.0)?;
    let current = inspect(&before.1, target.number, Some(&target.head_sha)).await?;
    let body = merge::approved(&current, &target, &expected, &method)?;
    if scope(caller, &target).await? != before {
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
        if scope(caller, &target).await? != before {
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

pub(crate) enum SingleAction<'a> {
    Merge { auto: bool, method: Option<&'a str> },
    DisableAuto,
}

// Even older renderer callers must recheck stack membership, since a PR
// can join a stack between opening an ordinary merge dialog and confirming it.
pub(crate) async fn single<C: Caller>(
    caller: &C,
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
    let _guard = CheckoutGuard::acquire(&path)?;
    let account = caller.account().ok_or(CHANGED)?;
    if let Some(t) = target.as_ref() {
        if t.folder != folder
            || t.number != n
            || head != Some(t.head_sha.as_str())
            || scope(caller, t).await? != (path.clone(), key.clone())
        {
            return Err(CHANGED.into());
        }
    }
    let check = || async {
        let linked = caller.folder(&account, folder).await?;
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
            crate::project::forge::review::merge_args(&num, auto, method, Some(&current.head))?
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
