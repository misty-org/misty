use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::pull_request::gh_json;
use super::repo_pull_requests::valid_repo;

const MOST_ISSUES: &str = "100";
const MOST_TEXT: usize = 60_000;

#[derive(Debug, Serialize)]
pub struct RepoIssueComment {
    pub id: String,
    pub author_login: String,
    pub body: String,
    pub created_at: String,
    pub url: String,
}

#[derive(Debug, Serialize)]
pub struct RepoIssue {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub open: bool,
    pub labels: Vec<String>,
    pub url: String,
    pub updated_at: String,
    pub author_login: String,
    pub comments: Vec<RepoIssueComment>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhIssue {
    number: u64,
    title: String,
    #[serde(default)]
    body: String,
    state: String,
    #[serde(default)]
    labels: Vec<GhLabel>,
    url: String,
    #[serde(default)]
    updated_at: String,
    author: Option<GhLogin>,
    #[serde(default)]
    comments: Vec<GhComment>,
}

#[derive(Debug, Deserialize)]
struct GhLabel {
    name: String,
}

#[derive(Debug, Deserialize)]
struct GhLogin {
    login: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhComment {
    #[serde(default)]
    id: String,
    author: Option<GhLogin>,
    #[serde(default)]
    body: String,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    url: String,
}

async fn gh_run(args: &[&str]) -> Option<String> {
    let program = crate::engines::resolve::find_program("gh")?;
    let mut command = crate::engines::resolve::command_for(&program);
    command
        .args(args)
        .current_dir(std::env::temp_dir())
        .env("PATH", crate::engines::resolve::search_path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    crate::engines::turn::own_group(&mut command);
    let output = tokio::time::timeout(Duration::from_secs(20), command.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn checked(repo: &str) -> Result<(), String> {
    if valid_repo(repo) {
        Ok(())
    } else {
        Err("That isn't a GitHub repository.".into())
    }
}

fn clipped(text: &str) -> Result<&str, String> {
    if text.len() > MOST_TEXT {
        Err("That text is too long for GitHub.".into())
    } else {
        Ok(text)
    }
}

fn number_from_url(url: &str) -> Option<u64> {
    url.trim_end_matches('/').rsplit('/').next()?.parse().ok()
}

#[tauri::command]
pub async fn project_repo_issues(repo: String) -> Result<Option<Vec<RepoIssue>>, String> {
    checked(&repo)?;
    let listed = gh_json::<Vec<GhIssue>>(
        &std::env::temp_dir(),
        &[
            "issue",
            "list",
            "--repo",
            &repo,
            "--state",
            "all",
            "--limit",
            MOST_ISSUES,
            "--json",
            "number,title,body,state,labels,url,updatedAt,author,comments",
        ],
    )
    .await;
    Ok(listed.map(|items| {
        items
            .into_iter()
            .map(|issue| RepoIssue {
                number: issue.number,
                title: issue.title,
                body: issue.body,
                open: issue.state.eq_ignore_ascii_case("open"),
                labels: issue.labels.into_iter().map(|label| label.name).collect(),
                url: issue.url,
                updated_at: issue.updated_at,
                author_login: issue.author.map(|author| author.login).unwrap_or_default(),
                comments: issue
                    .comments
                    .into_iter()
                    .map(|comment| RepoIssueComment {
                        id: if comment.id.is_empty() {
                            comment.url.clone()
                        } else {
                            comment.id
                        },
                        author_login: comment
                            .author
                            .map(|author| author.login)
                            .unwrap_or_default(),
                        body: comment.body,
                        created_at: comment.created_at,
                        url: comment.url,
                    })
                    .collect(),
            })
            .collect()
    }))
}

#[derive(Debug, Serialize)]
pub struct MadeIssue {
    pub number: u64,
    pub url: String,
}

#[tauri::command]
pub async fn project_issue_create(
    repo: String,
    title: String,
    body: String,
) -> Result<Option<MadeIssue>, String> {
    checked(&repo)?;
    let title = clipped(title.trim())?;
    if title.is_empty() {
        return Err("An issue needs a title.".into());
    }
    let body = clipped(&body)?;
    let Some(url) = gh_run(&[
        "issue", "create", "--repo", &repo, "--title", title, "--body", body,
    ])
    .await
    else {
        return Ok(None);
    };
    let url = url.lines().last().unwrap_or_default().trim().to_owned();
    Ok(number_from_url(&url).map(|number| MadeIssue { number, url }))
}

#[tauri::command]
pub async fn project_issue_update(
    repo: String,
    number: u64,
    title: Option<String>,
    body: Option<String>,
    open: Option<bool>,
    add_labels: Option<Vec<String>>,
    remove_labels: Option<Vec<String>>,
) -> Result<bool, String> {
    checked(&repo)?;
    let issue = number.to_string();
    let mut ok = true;
    if title.is_some() || body.is_some() {
        let mut args = vec!["issue", "edit", issue.as_str(), "--repo", repo.as_str()];
        if let Some(title) = title.as_deref() {
            args.extend(["--title", clipped(title.trim())?]);
        }
        if let Some(body) = body.as_deref() {
            args.extend(["--body", clipped(body)?]);
        }
        ok &= gh_run(&args).await.is_some();
    }
    let added = add_labels.unwrap_or_default().join(",");
    if !added.is_empty() {
        gh_run(&[
            "issue",
            "edit",
            &issue,
            "--repo",
            &repo,
            "--add-label",
            &added,
        ])
        .await;
    }
    let removed = remove_labels.unwrap_or_default().join(",");
    if !removed.is_empty() {
        gh_run(&[
            "issue",
            "edit",
            &issue,
            "--repo",
            &repo,
            "--remove-label",
            &removed,
        ])
        .await;
    }
    if let Some(open) = open {
        let verb = if open { "reopen" } else { "close" };
        ok &= gh_run(&["issue", verb, &issue, "--repo", &repo])
            .await
            .is_some();
    }
    Ok(ok)
}

#[tauri::command]
pub async fn project_issue_comment(
    repo: String,
    number: u64,
    body: String,
) -> Result<bool, String> {
    checked(&repo)?;
    let body = clipped(&body)?;
    if body.trim().is_empty() {
        return Err("A comment needs words.".into());
    }
    let issue = number.to_string();
    Ok(
        gh_run(&["issue", "comment", &issue, "--repo", &repo, "--body", body])
            .await
            .is_some(),
    )
}

#[cfg(test)]
mod tests {
    use super::number_from_url;

    #[test]
    fn reads_the_number_off_an_issue_address() {
        assert_eq!(
            number_from_url("https://github.com/acme/web/issues/42"),
            Some(42)
        );
        assert_eq!(
            number_from_url("https://github.com/acme/web/issues/42/"),
            Some(42)
        );
        assert_eq!(number_from_url("not a url"), None);
    }
}
