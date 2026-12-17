// T3's cross-project issue/PR list. Provider-only requests never touch a checkout. Use an
// explicit provider target so CLI defaults cannot route to another project.
pub(crate) mod checks;
pub(crate) mod stacks;
mod detail;
mod graphql;
pub(crate) mod fields;
mod pages;
pub(crate) mod templates;
pub(crate) mod reviewers;
pub(crate) mod projects;
use super::{
    augmented_cli_path, provider_data::parse_labels_and_colors, ForgeIssue, ForgePullRequest,
};
use crate::repository::remote::remote_key;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{path::Path, process::Stdio, time::Duration};

const MISMATCH: &str = "Check the project's linked repository and local origin.";
const UNAVAILABLE: &str = "Check the provider CLI and its sign-in for this project.";

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Issues,
    Prs,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Filter {
    Open,
    Merged,
    Closed,
    All,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    repository: String,
    viewer: Option<String>,
    items: Vec<Row>,
    next: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_count: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    number: u64,
    url: String,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum TrackerResult {
    List(Page),
    Issue(ForgeIssue),
    PullRequest(ForgePullRequest),
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
struct Row {
    number: u64,
    title: String,
    url: String,
    state: String,
    author: String,
    head_branch: String,
    is_draft: bool,
    labels: Vec<String>,
    people: Vec<String>,
    created_at: String,
    updated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    stats: Option<DiffStats>,
}

#[derive(Serialize, Deserialize, Debug)]
struct DiffStats {
    additions: u32,
    deletions: u32,
}

fn target(address: &str) -> Result<String, &'static str> {
    let key = remote_key(address).ok_or(MISMATCH)?;
    let (host, path) = key.split_once('/').ok_or(MISMATCH)?;
    let valid = path.split('/').all(|part| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && !part.starts_with('-')
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    });
    if !valid || !path.contains('/') || (host == "github.com" && path.matches('/').count() != 1) {
        return Err(MISMATCH);
    }
    if !matches!(host, "github.com" | "gitlab.com") {
        return Err("Open this provider in its individual project.");
    }
    // No credentials, alternate ports or URL rewrites on a background read.
    let raw = address.trim().trim_end_matches('/');
    let raw = raw.strip_suffix(".git").unwrap_or(raw);
    let ssh = format!("git@{host}:{path}");
    if ![format!("https://{key}"), format!("ssh://git@{key}"), ssh]
        .iter()
        .any(|s| s.eq_ignore_ascii_case(raw))
    {
        return Err(MISMATCH);
    }
    Ok(key)
}

pub(in crate::repository) fn origin(
    root: &Path,
    configured: Option<&str>,
) -> Result<String, &'static str> {
    let repo = git2::Repository::open(root).map_err(|_| MISMATCH)?;
    if repo
        .workdir()
        .and_then(|p| p.canonicalize().ok())
        .as_deref()
        != Some(root)
    {
        return Err(MISMATCH);
    }
    let remote = repo.find_remote("origin").map_err(|_| MISMATCH)?;
    let key = target(remote.url().ok_or(MISMATCH)?)?;
    if let Some(configured) = configured {
        if !key.eq_ignore_ascii_case(&target(configured)?) {
            return Err(MISMATCH);
        }
    }
    Ok(key)
}

pub(in crate::repository) fn neutral_dir() -> Result<std::path::PathBuf, &'static str> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .ok_or(UNAVAILABLE)
}

async fn cli(program: &str, args: &[&str], root: &Path) -> Result<String, &'static str> {
    cli_with_input(program, args, root, None).await
}

// Keep tracker descriptions out of argv, trace output and temporary files.
pub(in crate::repository) async fn cli_with_input(
    program: &str,
    args: &[&str],
    root: &Path,
    input: Option<Vec<u8>>,
) -> Result<String, &'static str> {
    let output = provider_output(program, args, root, input).await?;
    if !output.status.success() {
        return Err(UNAVAILABLE);
    }
    String::from_utf8(output.stdout).map_err(|_| UNAVAILABLE)
}

// The stacks endpoint distinguishes a verified host 404 from an unconfirmed lookup.
async fn provider_output(
    program: &str,
    args: &[&str],
    root: &Path,
    input: Option<Vec<u8>>,
) -> Result<std::process::Output, &'static str> {
    let mut command = tokio::process::Command::new(program);
    command
        .args(args)
        .current_dir(root)
        .env("PATH", augmented_cli_path())
        .env("GH_PROMPT_DISABLED", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GH_REPO")
        .env_remove("GITLAB_REPO")
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    let request = async {
        let Some(bytes) = input else {
            return command.output().await;
        };
        use tokio::io::AsyncWriteExt;
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut pipe = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::other("Missing provider input"))?;
        let ((), output) = tokio::try_join!(
            async move {
                pipe.write_all(&bytes).await?;
                pipe.shutdown().await
            },
            child.wait_with_output()
        )?;
        Ok(output)
    };
    let output = tokio::time::timeout(Duration::from_secs(20), request)
        .await
        .map_err(|_| "The provider timed out.")?
        .map_err(|_| UNAVAILABLE)?;
    if output.stdout.len() > 8 * 1024 * 1024 {
        return Err(UNAVAILABLE);
    }
    Ok(output)
}

fn verify_identity(key: &str, kind: Kind, number: u64, url: &str) -> Result<(), &'static str> {
    let gitlab = key.starts_with("gitlab.com/");
    if !(1..=9007199254740991).contains(&number) {
        return Err(MISMATCH);
    }
    let route = match (kind, gitlab) {
        (Kind::Prs, true) => "-/merge_requests",
        (Kind::Issues, true) => "-/issues",
        (Kind::Prs, false) => "pull",
        (Kind::Issues, false) => "issues",
    };
    if !url.eq_ignore_ascii_case(&format!("https://{key}/{route}/{number}")) {
        return Err(MISMATCH);
    }
    Ok(())
}

fn row(item: &Value, key: &str, kind: Kind) -> Result<Row, &'static str> {
    let gitlab = key.starts_with("gitlab.com/");
    let field = |gh: &str, gl: &str| {
        item[if gitlab { gl } else { gh }]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    let number = item[if gitlab { "iid" } else { "number" }]
        .as_u64()
        .ok_or(MISMATCH)?;
    let url = field("url", "web_url");
    verify_identity(key, kind, number, &url)?;
    let account = if gitlab { "username" } else { "login" };
    let users = match kind {
        Kind::Issues => "assignees",
        Kind::Prs if gitlab => "reviewers",
        Kind::Prs => "reviewRequests",
    };
    let people = item[users]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a[account].as_str().map(str::to_owned))
        .collect();
    let mut state = field("state", "state").to_ascii_lowercase();
    if state == "opened" {
        state = "open".into();
    }
    Ok(Row {
        number,
        title: field("title", "title"),
        url,
        state,
        author: item["author"][account]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        head_branch: field("headRefName", "source_branch"),
        is_draft: item[if gitlab { "draft" } else { "isDraft" }]
            .as_bool()
            .unwrap_or(false),
        labels: parse_labels_and_colors(item).0,
        people,
        created_at: field("createdAt", "created_at"),
        updated_at: field("updatedAt", "updated_at"),
        stats: if kind == Kind::Prs && !gitlab {
            DiffStats::deserialize(item).ok()
        } else {
            None
        },
    })
}

#[tauri::command]
pub async fn repo_tracker_list<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    folder: Option<String>,
    remote: Option<String>,
    kind: Kind,
    filter: Filter,
    cursor: Option<String>,
    item: Option<Item>,
) -> Result<TrackerResult, String> {
    if item.is_some() && (folder.is_none() || cursor.is_some()) {
        return Err(MISMATCH.into());
    }
    if kind == Kind::Issues && filter == Filter::Merged {
        return Err("Invalid issue state.".into());
    }
    let verify_window = || -> Result<(), String> {
        crate::project::person_window(&webview)?;
        if account.is_empty()
            || crate::agents::run_control::windows::account_of_window(webview.label()).as_deref()
                != Some(account.as_str())
        {
            return Err("This account is no longer active.".into());
        }
        Ok(())
    };
    verify_window()?;
    let (root, repository) = match folder.as_deref() {
        Some(folder) => {
            let root = crate::project::workspace_folder(&webview, &account, folder).await?;
            let key = origin(&root, remote.as_deref())?;
            (root, key)
        }
        None => {
            // Do not inherit a repository's cwd or read a path from the renderer.
            let key = target(remote.as_deref().ok_or(MISMATCH)?)?;
            let root = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf))
                .ok_or(UNAVAILABLE)?;
            (root, key)
        }
    };
    let result = if let Some(item) = item {
        detail::read(&root, &repository, kind, filter, &item).await?
    } else {
        TrackerResult::List(pages::list(&root, &repository, kind, filter, cursor.as_deref()).await?)
    };
    verify_window()?;
    if let Some(folder) = folder {
        if crate::project::workspace_folder(&webview, &account, &folder).await? != root
            || origin(&root, remote.as_deref())? != repository
        {
            return Err(MISMATCH.into());
        }
    }
    verify_window()?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pinned_target_matches_only_the_linked_origin() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let repo = git2::Repository::init(&root).unwrap();
        repo.remote("origin", "git@github.com:misty/client.git")
            .unwrap();
        assert_eq!(
            origin(&root, Some("https://github.com/Misty/client/")).unwrap(),
            "github.com/misty/client"
        );
        assert!(origin(&root, Some("https://github.com/another/client")).is_err());
        assert_eq!(
            target("ssh://git@gitlab.com/group/sub/project.git").unwrap(),
            "gitlab.com/group/sub/project"
        );
        for address in [
            "https://github.com/user/../org",
            "https://token@github.com/user/project",
            "https://github.com:444/org/project",
            "file:///tmp/dir",
            "https://github.com/org/-x",
            "https://github.com.evil/org/project",
            "https://gitlab.com/org/repo?branch=z",
        ] {
            assert!(target(address).is_err(), "{address}");
        }
    }
    #[test]
    fn verifies_item_urls_without_returning_bodies_or_credentials() {
        let pr = json!({"number":2,"url":"https://github.com/Org/Repo/pull/2","author":{"login":"a"},"reviewRequests":[{"login":"b"},{"slug":"group"}],"isDraft":true,"body":"sensitive","labels":[{"name":"ui"}]});
        let summary = row(&pr, "github.com/org/repo", Kind::Prs).unwrap();
        assert_eq!(summary.people, ["b"]);
        assert_eq!(summary.labels, ["ui"]);
        assert!(!serde_json::to_string(&summary)
            .unwrap()
            .contains("sensitive"));
        assert!(row(&pr, "github.com/another/repo", Kind::Prs).is_err());
        assert!(row(&pr, "github.com/org/repo", Kind::Issues).is_err());
        let issue = json!({"iid":2,"web_url":"https://gitlab.com/a/b/-/issues/2","state":"opened","assignees":[{"username":"t"}]});
        let summary = row(&issue, "gitlab.com/a/b", Kind::Issues).unwrap();
        assert_eq!(summary.people, ["t"]);
        assert_eq!(summary.state, "open");
    }
}
