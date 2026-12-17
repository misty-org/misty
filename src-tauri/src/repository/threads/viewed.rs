// Adapted from Orca 298e0587, pull-request-detail-context.ts and pr-file-viewed.ts.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
use super::{github_checkout, query_page, run_cli, verified_pr, CheckoutWrite, Target};
use crate::agents::run_control::windows::account_of_window;
use crate::project::workspace_folder;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

pub(crate) mod line_comment;

const FILES: &str = r#"query=query($owner: String!, $repo: String!, $pr: Int!, $cursor: String) {
  viewer { id }
  rateLimit { remaining }
  repository(owner: $owner, name: $repo) {
    pullRequest(number: $pr) {
      id url headRefOid baseRefOid
      files(first: 100, after: $cursor) {
        pageInfo { hasNextPage endCursor }
        nodes { path viewerViewedState }
      }
    }
  }
}"#;

// Keep the same GraphQL reserve as Orca's github/api/rate-limit.ts.
const MIN_REMAINING_GRAPHQL: u64 = 50;
const CHANGED: &str =
    "The pull request or GitHub account changed. Refresh the files and try again.";
const INVALID: &str = "GitHub returned incomplete file review progress.";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    viewer: String,
    base_sha: String,
    files: BTreeMap<String, bool>,
    next: Option<String>,
    #[serde(skip)]
    pull_request_id: String,
    #[serde(skip)]
    remaining: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Change {
    viewer: String,
    base_sha: String,
    path: String,
    viewed: bool,
}

fn nonempty(value: &Value) -> Result<String, String> {
    value
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| INVALID.to_owned())
}

fn read_page(response: &Value, target: &Target) -> Result<Page, String> {
    let pr = verified_pr(response, target)?;
    let page = &pr["files"];
    let info = &page["pageInfo"];
    let next = match info["hasNextPage"].as_bool() {
        Some(true) => {
            let next = nonempty(&info["endCursor"])?;
            if target.cursor.as_ref() == Some(&next) {
                return Err(INVALID.into());
            }
            Some(next)
        }
        Some(false) => None,
        None => return Err(INVALID.into()),
    };
    let remaining = response["data"]["rateLimit"]["remaining"]
        .as_u64()
        .ok_or(INVALID)?;
    if next.is_some() && remaining <= MIN_REMAINING_GRAPHQL {
        return Err("GitHub is near its request limit. Refresh review progress later.".into());
    }
    let mut files = BTreeMap::new();
    for file in page["nodes"].as_array().ok_or(INVALID)? {
        let viewed = match file["viewerViewedState"].as_str() {
            Some("VIEWED") => true,
            Some("UNVIEWED" | "DISMISSED") => false,
            _ => return Err(INVALID.into()),
        };
        if files.insert(nonempty(&file["path"])?, viewed).is_some() {
            return Err(INVALID.into());
        }
    }
    Ok(Page {
        viewer: nonempty(&response["data"]["viewer"]["id"])?,
        base_sha: nonempty(&pr["baseRefOid"])?,
        pull_request_id: nonempty(&pr["id"])?,
        remaining,
        files,
        next,
    })
}

fn fetch(root: &Path, target: &Target) -> Result<Page, String> {
    let cwd = github_checkout(root.to_str().ok_or("Invalid checkout.")?)?;
    read_page(&query_page(cwd, target, FILES)?, target)
}

#[tauri::command]
pub async fn repo_pr_viewed_page<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    folder: String,
    target: Target,
) -> Result<Page, String> {
    let account = account_of_window(webview.label()).ok_or(CHANGED)?;
    let root = workspace_folder(&webview, &account, &folder).await?;
    let page = tokio::task::spawn_blocking(move || fetch(&root, &target))
        .await
        .map_err(|err| err.to_string())??;
    workspace_folder(&webview, &account, &folder).await?;
    Ok(page)
}

fn mutation(page: &Page, change: &Change) -> Result<(&'static str, Vec<String>), String> {
    if page.viewer != change.viewer
        || page.base_sha != change.base_sha
        || page.files.get(&change.path) != Some(&!change.viewed)
    {
        return Err(CHANGED.into());
    }
    if page.remaining <= MIN_REMAINING_GRAPHQL {
        return Err("GitHub is near its request limit. Try again later.".into());
    }
    let mutation = if change.viewed {
        "markFileAsViewed"
    } else {
        "unmarkFileAsViewed"
    };
    let query = format!(
        r#"query=mutation($pullRequestId: ID!, $path: String!) {{
      {mutation}(input: {{ pullRequestId: $pullRequestId, path: $path }}) {{
        pullRequest {{ id url headRefOid baseRefOid }}
      }}
    }}"#
    );
    // Raw GraphQL variables, never file arguments or a renderer-provided node ID.
    Ok((
        mutation,
        vec![
            "api".into(),
            "graphql".into(),
            "--hostname".into(),
            "github.com".into(),
            "-f".into(),
            query,
            "-f".into(),
            format!("pullRequestId={}", page.pull_request_id),
            "-f".into(),
            format!("path={}", change.path),
        ],
    ))
}

fn confirmed(data: &Value, op: &str, page: &Page, target: &Target) -> bool {
    let pr = &data["data"][op]["pullRequest"];
    data["errors"].is_null()
        && pr["id"] == page.pull_request_id
        && pr["url"] == target.url
        && pr["headRefOid"] == target.head_sha
        && pr["baseRefOid"] == page.base_sha
}

#[tauri::command]
pub async fn repo_pr_set_viewed<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    folder: String,
    target: Target,
    change: Change,
) -> Result<(), String> {
    write_file(webview, folder, target, move |root, target, page| {
        let (op, args) = mutation(page, &change)?;
        let error = "GitHub did not confirm this file's viewed status. Refresh review progress.";
        let raw = run_cli(
            "gh",
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
            root,
        )
        .map_err(|_| error)?;
        let result: Value = serde_json::from_str(&raw).map_err(|_| error)?;
        confirmed(&result, op, page, target)
            .then_some(())
            .ok_or_else(|| error.to_owned())
    })
    .await
}

async fn write_file<R: tauri::Runtime, T: Send + 'static>(
    webview: tauri::Webview<R>,
    folder: String,
    target: Target,
    run: impl FnOnce(&Path, &Target, &Page) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let account = account_of_window(webview.label()).ok_or(CHANGED)?;
    let root = workspace_folder(&webview, &account, &folder).await?;
    // Refetch the exact page after acquiring the checkout guard. Do not let a
    // stale UI apply a write to a replacement head, path or viewer.
    let (guard, target, page) = tokio::task::spawn_blocking(move || {
        let guard = CheckoutWrite::acquire(&root)?;
        let page = fetch(&root, &target)?;
        Ok::<_, String>((guard, target, page))
    })
    .await
    .map_err(|err| err.to_string())??;
    let root = workspace_folder(&webview, &account, &folder).await?;
    tokio::task::spawn_blocking(move || {
        let _guard = guard;
        run(&root, &target, &page)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> (Target, Value, Change) {
        let target = Target {
            number: 42,
            url: "https://github.com/example/repo/pull/42".into(),
            head_sha: "ca".repeat(20),
            cursor: Some("before".into()),
        };
        let data = json!({"data":{"viewer":{"id":"me"}, "rateLimit":{"remaining":2000},
            "repository":{"pullRequest":{
                "id":"PR_x", "url":target.url, "headRefOid":target.head_sha, "baseRefOid":"ba".repeat(20),
                "files":{"nodes":[{"path":"@a b.ts","viewerViewedState":"DISMISSED"},
                    {"path":"renamed.md","viewerViewedState":"VIEWED"}],
                    "pageInfo":{"hasNextPage":true,"endCursor":"next=="}}}}}});
        let change = Change {
            viewer: "me".into(),
            base_sha: "ba".repeat(20),
            path: "@a b.ts".into(),
            viewed: true,
        };
        (target, data, change)
    }

    #[test]
    fn viewed_writes_use_confirmed_pr_and_literal_paths_only() {
        let (target, data, mut change) = fixture();
        let page = read_page(&data, &target).unwrap();
        assert_eq!(page.next.as_deref(), Some("next=="));
        let (op, args) = mutation(&page, &change).unwrap();
        assert_eq!(op, "markFileAsViewed");
        assert!(args[5].contains("markFileAsViewed(input:"));
        assert_eq!(
            &args[6..],
            ["-f", "pullRequestId=PR_x", "-f", "path=@a b.ts"]
        );
        change.path = "renamed.md".into();
        assert!(mutation(&page, &change).is_err());
        change.viewed = false;
        assert_eq!(mutation(&page, &change).unwrap().0, "unmarkFileAsViewed");
        change.path = "../other".into();
        assert!(mutation(&page, &change).is_err());
    }

    #[test]
    fn rejects_changed_accounts_bases_heads_and_provider_errors() {
        let (mut target, mut data, mut change) = fixture();
        let page = read_page(&data, &target).unwrap();
        let mut response = json!({"data":{"markFileAsViewed":{"pullRequest":data["data"]["repository"]["pullRequest"]}}});
        assert!(confirmed(&response, "markFileAsViewed", &page, &target));
        response["errors"] = json!([{"message":"rejected"}]);
        assert!(!confirmed(&response, "markFileAsViewed", &page, &target));
        change.viewer = "other".into();
        assert!(mutation(&page, &change).is_err());
        change.viewer = "me".into();
        change.base_sha = "bc".repeat(20);
        assert!(mutation(&page, &change).is_err());
        target.head_sha = "de".repeat(20);
        assert!(read_page(&data, &target).is_err());
        data["errors"] = json!([{"message":"partial"}]);
        assert!(read_page(&data, &fixture().0).is_err());
    }

    #[test]
    fn rejects_repeated_cursors_partial_pages_and_low_rate_budget() {
        let (mut target, mut data, change) = fixture();
        target.cursor = Some("next==".into());
        assert!(read_page(&data, &target).is_err());
        target.cursor = None;
        data["data"]["rateLimit"]["remaining"] = json!(50);
        assert!(read_page(&data, &target).is_err());
        data["data"]["repository"]["pullRequest"]["files"]["pageInfo"]["hasNextPage"] =
            json!(false);
        let page = read_page(&data, &target).unwrap();
        assert!(mutation(&page, &change).is_err());
        data["data"]["repository"]["pullRequest"]["files"]["nodes"][0]["viewerViewedState"] =
            Value::Null;
        assert!(read_page(&data, &target).is_err());
    }
}
