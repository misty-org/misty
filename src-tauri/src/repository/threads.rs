// Adapted from Orca's pr-review-threads-query.ts and resolve-review-thread.ts.
// MIT, see NOTICE. Only the named checkout, reviewed PR and its own threads
// can be addressed. The renderer cannot send a GraphQL query or REST route.
use super::forge::run_cli;
use super::review::github_checkout;
use super::write_guard::CheckoutWrite;
use crate::project::person_window;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;

pub(crate) mod reactions;
pub(crate) mod viewed;

const THREADS: &str = r#"query=query($owner: String!, $repo: String!, $pr: Int!, $cursor: String) {
  viewer { id login }
  repository(owner: $owner, name: $repo) { pullRequest(number: $pr) {
    url headRefOid
    reviewThreads(first: 20, after: $cursor) {
      pageInfo {hasNextPage endCursor}
      nodes {
        id isResolved isOutdated line startLine originalLine originalStartLine diffSide
        rootHunk: comments(first: 1) { nodes { diffHunk } }
        comments(first: 100) { pageInfo {hasNextPage} nodes {
          id databaseId author { login } body createdAt url path viewerDidAuthor viewerCanUpdate
          reactionGroups { content viewerHasReacted reactors { totalCount } }
        } }
      }
    }
  } }
}"#;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Target {
    number: u32,
    head_sha: String,
    url: String,
    cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Action {
    Reply { body: String },
    Resolve,
    Reopen,
}

fn check_target(target: &Target) -> Result<(), String> {
    if target.number == 0
        || target.number > i32::MAX as u32
        || target.head_sha.len() != 40
        || !target.head_sha.bytes().all(|b| b.is_ascii_hexdigit())
        || !target.url.starts_with("https://github.com/")
        || !target.url.ends_with(&format!("/pull/{}", target.number))
        || target.cursor.as_ref().is_some_and(|s| {
            s.is_empty()
                || s.len() > 1024
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"+/=_-:".contains(&b))
        })
    {
        return Err("Open the GitHub pull request again.".into());
    }
    Ok(())
}

fn verified_pr<'a>(response: &'a Value, target: &Target) -> Result<&'a Value, String> {
    let pr = &response["data"]["repository"]["pullRequest"];
    if !response["errors"].is_null()
        || pr["url"] != target.url
        || pr["headRefOid"] != target.head_sha
    {
        return Err(
            "The pull request changed or is unavailable. Refresh it before continuing.".into(),
        );
    }
    Ok(pr)
}

fn read_page(response: &Value, target: &Target) -> Result<Value, String> {
    let pr = verified_pr(response, target)?;
    let threads = &pr["reviewThreads"];
    let nodes = threads["nodes"]
        .as_array()
        .ok_or("Missing review threads.")?;
    let mut items = Vec::new();
    for row in nodes {
        let id = row["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("Missing review thread identity.")?;
        let comments = row["comments"]["nodes"]
            .as_array()
            .ok_or("Missing review comments.")?;
        let Some(first) = comments.first() else {
            continue;
        };
        let line = row["line"]
            .as_u64()
            .or_else(|| row["originalLine"].as_u64());
        let start = if row["line"].is_null() {
            &row["originalStartLine"]
        } else {
            &row["startLine"]
        };
        let entries: Vec<_> = comments
            .iter()
            .map(|c| {
                json!({
                    "id":c["databaseId"].as_u64().map(|id| id.to_string()),
                    "author":c["author"]["login"].as_str().unwrap_or("Deleted user"),
                    "body":c["body"].as_str().unwrap_or(""),
                    "createdAt":c["createdAt"], "url":c["url"],
                    "reactions": reactions::summary(response,pr,id,c)
                })
            })
            .collect();
        items.push(json!({
            "id": id, "resolved":row["isResolved"] == true, "outdated":row["isOutdated"] == true,
            "left":row["diffSide"] == "LEFT", "line":line, "start":start,
            "path": first["path"].as_str().unwrap_or(""),
            "hunk":row["rootHunk"]["nodes"][0]["diffHunk"],
            "moreReplies": row["comments"]["pageInfo"]["hasNextPage"]==true, "comments":entries
        }));
    }
    let next = if threads["pageInfo"]["hasNextPage"] == true {
        Some(
            threads["pageInfo"]["endCursor"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("Missing page of review threads.")?,
        )
    } else {
        None
    };
    Ok(json!({"threads":items,"next":next}))
}

fn query_page(cwd: &Path, target: &Target, query: &'static str) -> Result<Value, String> {
    check_target(target)?;
    let pr = format!("pr={}", target.number);
    let cursor = target.cursor.as_ref().map(|s| format!("cursor={s}"));
    let mut args = vec![
        "api",
        "graphql",
        "--hostname",
        "github.com",
        "-f",
        query,
        "-F",
        "owner={owner}",
        "-F",
        "repo={repo}",
        "-F",
        &pr,
    ];
    if let Some(ref value) = cursor {
        args.extend(["-f", value]);
    }
    let response = run_cli("gh", &args, cwd).map_err(|_| {
        "Could not load the GitHub review. Check your GitHub CLI sign-in and repository access."
    })?;
    serde_json::from_str(&response).map_err(|_| "Invalid GitHub review response.".to_owned())
}

fn fetch(cwd: &Path, target: &Target) -> Result<Value, String> {
    let data = query_page(cwd, target, THREADS)?;
    read_page(&data, target)
}

#[tauri::command]
pub async fn repo_pr_threads(
    webview: tauri::Webview,
    folder: String,
    target: Target,
) -> Result<Value, String> {
    person_window(&webview)?;
    tokio::task::spawn_blocking(move || fetch(github_checkout(&folder)?, &target))
        .await
        .map_err(|e| e.to_string())?
}

fn github_slug(target: &Target) -> Result<&str, String> {
    let slug = target
        .url
        .strip_prefix("https://github.com/")
        .and_then(|url| url.rsplit_once("/pull/"))
        .map(|p| p.0)
        .ok_or("Missing GitHub repository.")?;
    if slug.split('/').count() != 2
        || !slug.split('/').all(|p| {
            !matches!(p, "" | ".." | ".")
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        })
    {
        return Err("Invalid GitHub repository.".into());
    }
    Ok(slug)
}

fn command(
    page: &Value,
    target: &Target,
    thread_id: &str,
    action: &Action,
) -> Result<Vec<String>, String> {
    let row = page["threads"]
        .as_array()
        .and_then(|threads| threads.iter().find(|t| t["id"] == thread_id))
        .ok_or("That thread changed. Refresh and try again.")?;
    let mut args = vec!["api".into(), "--hostname".into(), "github.com".into()];
    match action {
        Action::Reply { body } => {
            if body.trim().is_empty() || body.len() > 60_000 || body.contains('\0') {
                return Err("Enter a reply of up to 60 KB.".into());
            }
            let id = row["comments"][0]["id"]
                .as_str()
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|n| *n > 0)
                .ok_or("The original comment is no longer available.")?;
            let slug = github_slug(target)?;
            args.extend([
                format!("repos/{slug}/pulls/{}/comments/{id}/replies", target.number),
                "-X".into(),
                "POST".into(),
                "-f".into(),
                format!("body={body}"),
            ]);
        }
        Action::Resolve | Action::Reopen => {
            let resolve = matches!(action, Action::Resolve);
            if row["resolved"] == resolve {
                return Err("The thread status changed. Refresh it before continuing.".into());
            }
            let mutation = if resolve {
                "resolveReviewThread"
            } else {
                "unresolveReviewThread"
            };
            args.extend(["graphql".into(),"-f".into(),format!("query=mutation($threadId: ID!) {{ {mutation}(input: {{ threadId: $threadId }}) {{ thread {{ isResolved }} }} }}"),"-f".into(),format!("threadId={thread_id}")]);
        }
    }
    Ok(args)
}

#[tauri::command]
pub async fn repo_pr_thread_action(
    webview: tauri::Webview,
    folder: String,
    target: Target,
    thread_id: String,
    action: Action,
) -> Result<(), String> {
    person_window(&webview)?;
    tokio::task::spawn_blocking(move || {
        let cwd = github_checkout(&folder)?;
        let _write = CheckoutWrite::acquire(cwd)?;
        let page = fetch(cwd, &target)?;
        let args = command(&page, &target, &thread_id, &action)?;
        let raw = run_cli(
            "gh",
            &args.iter().map(String::as_str).collect::<Vec<_>>(),
            cwd,
        )
        .map_err(|_| "GitHub did not confirm the change. Refresh before trying again.")?;
        let data: Value = serde_json::from_str(&raw)
            .map_err(|_| "Invalid response. Refresh the review thread.")?;
        let ok = match action {
            Action::Reply { .. } => data["id"].as_u64().is_some(),
            Action::Resolve => data["data"]["resolveReviewThread"]["thread"]["isResolved"] == true,
            Action::Reopen => {
                data["data"]["unresolveReviewThread"]["thread"]["isResolved"] == false
            }
        };
        if ok && data["errors"].is_null() {
            Ok(())
        } else {
            Err("Refresh to check the review thread before trying again.".into())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    fn target() -> Target {
        Target {
            number: 24,
            head_sha: "ab".repeat(20),
            url: "https://github.com/owner/test/pull/24".into(),
            cursor: None,
        }
    }
    fn response() -> Value {
        let t = target();
        json!({"data":{"repository":{"pullRequest":{"url":t.url,"headRefOid":t.head_sha,"reviewThreads":{
            "pageInfo":{"hasNextPage":true,"endCursor":"abc=="},
            "nodes":[{"id":"thread-a","isResolved":false,"isOutdated":true,"originalLine":34,"originalStartLine":30,"diffSide":"LEFT","rootHunk":{"nodes":[{"diffHunk":"-old"}]},"comments":{"nodes":[
                {"databaseId":62,"path":"lib/a.ts","author":{"login":"tester"},"body":"first"},
                {"databaseId":63,"path":"lib/a.ts","author":null,"body":"second"}
            ]}}]
        }}}}})
    }
    #[test]
    fn recovers_original_line_and_reply_context() {
        let page = read_page(&response(), &target()).unwrap();
        let thread = &page["threads"][0];
        assert_eq!(page["next"], "abc==");
        assert_eq!(thread["line"], 34);
        assert_eq!(thread["start"], 30);
        assert_eq!(thread["left"], true);
        assert_eq!(thread["hunk"], "-old");
        assert_eq!(thread["comments"][1]["author"], "Deleted user");
    }
    #[test]
    fn rejects_stale_heads_mismatched_targets_and_partial_errors() {
        let mut t = target();
        t.head_sha = "dd".repeat(20);
        assert!(read_page(&response(), &t).is_err());
        t = target();
        t.url = "https://github.com/another/test/pull/24".into();
        assert!(read_page(&response(), &t).is_err());
        let mut data = response();
        data["errors"] = json!([{"message":"partial"}]);
        assert!(read_page(&data, &target()).is_err());
        t.cursor = Some("@file".into());
        assert!(check_target(&t).is_err());
    }
    #[test]
    fn replies_are_literal_and_always_use_the_parent_in_the_verified_repo() {
        let t = target();
        let page = read_page(&response(), &t).unwrap();
        let action = Action::Reply {
            body: "@name\n--help".into(),
        };
        assert!(command(&page, &t, "another", &action).is_err());
        let args = command(&page, &t, "thread-a", &action).unwrap();
        assert_eq!(
            args,
            [
                "api",
                "--hostname",
                "github.com",
                "repos/owner/test/pulls/24/comments/62/replies",
                "-X",
                "POST",
                "-f",
                "body=@name\n--help"
            ]
        );
        assert!(command(&page, &t, "thread-a", &Action::Reply { body: "   ".into() }).is_err());
        assert!(command(&page, &t, "thread-a", &Action::Reopen).is_err());
        assert!(command(&page, &t, "thread-a", &Action::Resolve).unwrap()[5]
            .contains("resolveReviewThread("));
    }
}
