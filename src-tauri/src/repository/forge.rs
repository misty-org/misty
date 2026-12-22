mod bitbucket;
mod patch;
mod provider_data;
pub(crate) mod tracker;
mod working;

use bitbucket::{fetch_bitbucket_issues_rest, fetch_bitbucket_prs_rest};
use patch::split_unified_patch;
use provider_data::{
    parse_github_checks, parse_github_review_comments, parse_gitlab_checks, parse_labels_and_colors,
};
pub(crate) use working::*;

const GH_PR_FIELDS: &str = "number,title,state,author,headRefName,headRefOid,mergeStateStatus,autoMergeRequest,baseRefName,url,isDraft,reviewDecision,statusCheckRollup,reviews,comments,body,createdAt,updatedAt,additions,deletions,changedFiles,labels";

const GH_ISSUE_FIELDS: &str =
    "number,title,state,author,url,labels,body,createdAt,updatedAt,assignees,comments";

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitItem {
    pub sha: String,
    pub short_sha: String,
    pub subject: String,
    pub author: String,
    pub date_iso: String,
    #[serde(default)]
    pub parent_ids: Vec<String>,
    #[serde(default)]
    pub decorations: String,
    #[serde(default)]
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitDiffFile {
    pub path: String,
    pub previous_path: Option<String>,
    pub added: u32,
    pub removed: u32,
    pub patch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitPatchDiff {
    pub ref_label: String,
    pub patch: String,
    pub files: Vec<GitDiffFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgePrCheck {
    pub name: String,
    pub status: String, // Legacy three-state status for older clients.
    #[serde(default)]
    pub provider_status: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgePrReviewComment {
    pub id: String,
    pub author: String,
    pub body: String,
    pub path: Option<String>,
    pub line: Option<u32>,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatusEntry {
    pub path: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRepoStatus {
    pub has_remotes: bool,
    pub branch: String,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub staged: Vec<GitStatusEntry>,
    pub unstaged: Vec<GitStatusEntry>,
    pub untracked: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgePullRequest {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub author: String,
    pub head_ref: String,
    #[serde(default)]
    pub head_sha: Option<String>,
    // GitLab's MR head is for verifying CI only. Keep GitHub review and merge
    // capability detection independent of this field.
    #[serde(default,skip_serializing_if = "Option::is_none")]
    pub ci_head_sha: Option<String>,
    #[serde(default)]
    pub merge_state: Option<String>,
    #[serde(default)]
    pub auto_merge: bool,
    pub base_ref: String,
    pub url: String,
    pub is_draft: bool,
    pub review_decision: Option<String>,
    pub checks: Vec<ForgePrCheck>,
    pub review_comments: Vec<ForgePrReviewComment>,
    pub body: String,
    pub created_at: String,
    pub updated_at: String,
    pub additions: u32,
    pub deletions: u32,
    pub changed_files: u32,
    pub labels: Vec<String>,
    #[serde(default)]
    pub label_colors: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeIssueComment {
    pub id: String,
    pub author: String,
    pub body: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeIssue {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub author: String,
    pub url: String,
    pub labels: Vec<String>,
    #[serde(default)]
    pub label_colors: HashMap<String, String>,
    pub body: String,
    pub created_at: String,
    pub updated_at: String,
    pub assignees: Vec<String>,
    pub comments: Vec<ForgeIssueComment>,
}

pub(crate) fn validate_folder(folder: &str) -> Result<&Path, String> {
    let trimmed = folder.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("That folder does not exist.".into());
    }
    if trimmed.starts_with('-') {
        return Err("Folder path must not start with '-'.".into());
    }
    let path = Path::new(trimmed);
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err("Folder path must be an absolute path without '..'.".into());
    }
    if !path.is_dir() {
        return Err("That folder does not exist.".into());
    }
    let canonical = std::fs::canonicalize(path)
        .map_err(|_| "That folder cannot be resolved.".to_owned())?;
    if let Some(misty_home) = ::files::paths::misty_home_dir() {
        let protected = std::fs::canonicalize(&misty_home).unwrap_or(misty_home);
        if canonical == protected || canonical.starts_with(&protected) {
            return Err("Misty's internal directory cannot be used as a repository folder.".into());
        }
    }
    Ok(path)
}

pub(super) fn augmented_cli_path() -> String {
    let current = std::env::var("PATH").unwrap_or_default();
    let sep = if cfg!(windows) { ";" } else { ":" };
    let extras: &[&str] = if cfg!(target_os = "macos") {
        &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"]
    } else if cfg!(windows) {
        &[]
    } else {
        &["/usr/local/bin", "/usr/bin", "/bin"]
    };
    let mut parts: Vec<&str> = current.split(sep).filter(|p| !p.is_empty()).collect();
    for extra in extras {
        if !parts.contains(extra) {
            parts.push(extra);
        }
    }
    parts.join(sep)
}

pub(crate) fn run_cli(program: &str, args: &[&str], cwd: &Path) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("PATH", augmented_cli_path())
        .output()
        .map_err(|err| format!("Couldn't run `{program}`: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        return Err(if detail.is_empty() {
            format!("`{program}` exited with status {}", output.status)
        } else {
            detail
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn push_with_upstream_fallback(cwd: &Path) -> Result<String, String> {
    match run_cli("git", &["push"], cwd) {
        Ok(out) => Ok(out),
        Err(err)
            if err.contains("has no upstream branch") || err.contains("no upstream configured") =>
        {
            run_cli("git", &["push", "-u", "origin", "HEAD"], cwd)
        }
        Err(err) => Err(err),
    }
}

pub(crate) fn detect_forge_url(raw: &str) -> &'static str {
    let trimmed = raw.trim();
    let host = if let Some((_, after)) = trimmed.split_once("://") {
        let authority = after.split('/').next().unwrap_or("");
        let host_port = authority
            .rsplit_once('@')
            .map_or(authority, |(_, rest)| rest);
        host_port
            .split(':')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
    } else if let Some((_, after)) = trimmed.split_once('@') {
        after.split(':').next().unwrap_or("").to_ascii_lowercase()
    } else {
        String::new()
    };
    let has_label = |label: &str| host == label || host.split('.').any(|part| part == label);
    if has_label("gitlab") {
        "gitlab"
    } else if host == "bitbucket.org" || host.ends_with(".bitbucket.org") {
        "bitbucket"
    } else if host == "dev.azure.com"
        || host.ends_with(".dev.azure.com")
        || host == "visualstudio.com"
        || host.ends_with(".visualstudio.com")
    {
        "azure"
    } else if host == "codeberg.org" || has_label("forgejo") || has_label("gitea") {
        "tea"
    } else {
        "github"
    }
}

pub(crate) fn detect_forge(cwd: &Path) -> &'static str {
    let url = run_cli("git", &["remote", "get-url", "origin"], cwd).unwrap_or_default();
    detect_forge_url(&url)
}

fn glab_list(cwd: &Path, resource: &str, state: &str) -> Result<String, String> {
    let mut args = vec![resource, "list", "-F", "json", "--per-page", "50"];
    match state {
        "closed" => args.push("--closed"),
        "merged" if resource == "mr" => args.push("--merged"),
        "all" => args.push("--all"),
        _ => {}
    }
    run_cli("glab", &args, cwd)
}

#[tauri::command]
pub async fn repo_pr_list(
    folder: String,
    state: Option<String>,
) -> Result<Vec<ForgePullRequest>, String> {
    let folder_for_detect = folder.clone();
    let (forge, remote_url) = tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder_for_detect)?;
        let forge = detect_forge(cwd);
        let url = run_cli("git", &["remote", "get-url", "origin"], cwd).unwrap_or_default();
        Ok::<(&'static str, String), String>((forge, url))
    })
    .await
    .map_err(|err| err.to_string())??;

    if forge == "bitbucket" {
        let folder_cli = folder.clone();
        let cli_result = tokio::task::spawn_blocking(move || {
            let cwd = validate_folder(&folder_cli)?;
            run_cli("bb", &["pr", "list", "--json"], cwd)
        })
        .await
        .map_err(|err| err.to_string())?;
        if let Ok(raw) = cli_result {
            if let Ok(items) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
                return Ok(items
                    .into_iter()
                    .map(|item| ForgePullRequest {
                        number: item["id"]
                            .as_u64()
                            .or_else(|| item["number"].as_u64())
                            .unwrap_or(0),
                        title: item["title"].as_str().unwrap_or("").to_owned(),
                        state: item["state"].as_str().unwrap_or("OPEN").to_owned(),
                        author: item["author"]["display_name"]
                            .as_str()
                            .or_else(|| item["author"]["nickname"].as_str())
                            .unwrap_or("")
                            .to_owned(),
                        head_sha: None,
                        ci_head_sha: None,
                        merge_state: None,
                        auto_merge: false,
                        head_ref: item["source"]["branch"]["name"]
                            .as_str()
                            .or_else(|| item["headRefName"].as_str())
                            .unwrap_or("")
                            .to_owned(),
                        base_ref: item["destination"]["branch"]["name"]
                            .as_str()
                            .or_else(|| item["baseRefName"].as_str())
                            .unwrap_or("")
                            .to_owned(),
                        url: item["links"]["html"]["href"]
                            .as_str()
                            .or_else(|| item["url"].as_str())
                            .unwrap_or("")
                            .to_owned(),
                        is_draft: item["draft"].as_bool().unwrap_or(false),
                        review_decision: None,
                        checks: Vec::new(),
                        review_comments: Vec::new(),
                        body: item["description"].as_str().unwrap_or("").to_owned(),
                        created_at: item["created_on"].as_str().unwrap_or("").to_owned(),
                        updated_at: item["updated_on"].as_str().unwrap_or("").to_owned(),
                        additions: 0,
                        deletions: 0,
                        changed_files: 0,
                        labels: Vec::new(),
                        label_colors: HashMap::new(),
                    })
                    .collect());
            }
        }
        return fetch_bitbucket_prs_rest(&remote_url).await;
    }

    let state_filter = match state.as_deref() {
        Some("closed") => "closed",
        Some("merged") => "merged",
        Some("all") => "all",
        _ => "open",
    };

    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let raw = match forge {
            "gitlab" => glab_list(cwd, "mr", state_filter)?,
            "tea" => run_cli("tea", &["pr", "list", "-o", "json"], cwd)?,
            "azure" => run_cli("az", &["repos", "pr", "list", "-o", "json"], cwd)?,
            _ => run_cli(
                "gh",
                &[
                    "pr",
                    "list",
                    "--state",
                    state_filter,
                    "--limit",
                    "50",
                    "--json",
                    GH_PR_FIELDS,
                ],
                cwd,
            )?,
        };
        let items: Vec<serde_json::Value> =
            serde_json::from_str(&raw).map_err(|err| format!("Couldn't parse PR list: {err}"))?;
        Ok(parse_prs(items, forge))
    })
    .await
    .map_err(|err| err.to_string())?
}

fn parse_prs(items: Vec<serde_json::Value>, forge: &str) -> Vec<ForgePullRequest> {
    let mut prs = Vec::with_capacity(items.len());
    for item in items {
        let number = item["number"]
            .as_u64()
            .or_else(|| item["iid"].as_u64())
            .or_else(|| item["pullRequestId"].as_u64())
            .unwrap_or(0);
        let title = item["title"].as_str().unwrap_or("").to_owned();
        let state = item["state"]
            .as_str()
            .or_else(|| item["status"].as_str())
            .unwrap_or("open")
            .to_owned();
        let author = item["author"]["login"]
            .as_str()
            .or_else(|| item["author"]["username"].as_str())
            .or_else(|| item["createdBy"]["displayName"].as_str())
            .unwrap_or("")
            .to_owned();
        let head_ref = item["headRefName"]
            .as_str()
            .or_else(|| item["source_branch"].as_str())
            .unwrap_or("")
            .to_owned();
        let base_ref = item["baseRefName"]
            .as_str()
            .or_else(|| item["target_branch"].as_str())
            .unwrap_or("")
            .to_owned();
        let url = item["url"]
            .as_str()
            .or_else(|| item["web_url"].as_str())
            .unwrap_or("")
            .to_owned();
        let is_draft = item["isDraft"]
            .as_bool()
            .or_else(|| item["draft"].as_bool())
            .unwrap_or(false);
        let review_decision = item["reviewDecision"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                if forge == "gitlab" {
                    if item["approved"].as_bool() == Some(true) {
                        Some("APPROVED".to_owned())
                    } else if item["detailed_merge_status"].as_str() == Some("not_approved") {
                        Some("REVIEW_REQUIRED".to_owned())
                    } else {
                        None
                    }
                } else {
                    None
                }
            });
        let checks = if forge == "gitlab" {
            parse_gitlab_checks(&item)
        } else {
            parse_github_checks(&item)
        };
        let review_comments = parse_github_review_comments(&item);
        let body = item["body"]
            .as_str()
            .or_else(|| item["description"].as_str())
            .unwrap_or("")
            .to_owned();
        let created_at = item["createdAt"]
            .as_str()
            .or_else(|| item["created_at"].as_str())
            .unwrap_or("")
            .to_owned();
        let updated_at = item["updatedAt"]
            .as_str()
            .or_else(|| item["updated_at"].as_str())
            .unwrap_or("")
            .to_owned();
        let additions = item["additions"].as_u64().unwrap_or(0) as u32;
        let deletions = item["deletions"].as_u64().unwrap_or(0) as u32;
        let changed_files = item["changedFiles"].as_u64().unwrap_or(0) as u32;
        let (labels, label_colors) = parse_labels_and_colors(&item);
        prs.push(ForgePullRequest {
            number,
            title,
            state,
            author,
            head_ref,
            head_sha: item["headRefOid"].as_str().map(str::to_owned),
            ci_head_sha: if forge == "gitlab" {
                item["sha"].as_str().or_else(|| item["diff_refs"]["head_sha"].as_str()).map(str::to_owned)
            } else { None },
            merge_state: item["mergeStateStatus"].as_str().map(str::to_owned),
            auto_merge: item["autoMergeRequest"].is_object(),
            base_ref,
            url,
            is_draft,
            review_decision,
            checks,
            review_comments,
            body,
            created_at,
            updated_at,
            additions,
            deletions,
            changed_files,
            labels,
            label_colors,
        });
    }
    prs
}

#[tauri::command]
pub async fn repo_pr_diff(folder: String, number: u64) -> Result<GitPatchDiff, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let num = number.to_string();
        let patch = match detect_forge(cwd) {
            "gitlab" => run_cli("glab", &["mr", "diff", &num], cwd)?,
            _ => run_cli("gh", &["pr", "diff", &num], cwd)?,
        };
        let files = split_unified_patch(&patch);
        Ok(GitPatchDiff {
            ref_label: format!("#{num}"),
            patch,
            files,
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_pr_comment(folder: String, number: u64, body: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let _write = super::write_guard::CheckoutWrite::acquire(cwd)?;
        let text = body.trim();
        if text.is_empty() {
            return Err("Comment cannot be empty.".into());
        }
        let num = number.to_string();
        match detect_forge(cwd) {
            "gitlab" => run_cli("glab", &["mr", "note", &num, "-m", text], cwd),
            _ => run_cli("gh", &["pr", "comment", &num, "--body", text], cwd),
        }
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_pr_review(
    folder: String,
    number: u64,
    event: String,
    body: String,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let _write = super::write_guard::CheckoutWrite::acquire(cwd)?;
        let num = number.to_string();
        let text = body.trim();
        let flag = match event.as_str() {
            "approve" => "--approve",
            "request-changes" => "--request-changes",
            _ => "--comment",
        };
        let mut args: Vec<&str> = vec!["pr", "review", &num, flag];
        if !text.is_empty() {
            args.push("--body");
            args.push(text);
        } else if flag != "--approve" {
            return Err("A review message is required.".into());
        }
        run_cli("gh", &args, cwd)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_pr_checkout(folder: String, number: u64) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let _write = super::write_guard::CheckoutWrite::acquire(cwd)?;
        let num = number.to_string();
        match detect_forge(cwd) {
            "gitlab" => run_cli("glab", &["mr", "checkout", &num], cwd),
            _ => run_cli("gh", &["pr", "checkout", &num], cwd),
        }
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_pr_create(
    folder: String,
    title: String,
    body: String,
    base: Option<String>,
    draft: bool,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let _write = super::write_guard::CheckoutWrite::acquire(cwd)?;
        let clean_title = title.trim();
        if clean_title.is_empty() {
            return Err("Pull request title is required.".into());
        }
        let base_trimmed = base
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('-'))
            .map(str::to_owned);
        let mut args: Vec<&str> = vec![
            "pr",
            "create",
            "--title",
            clean_title,
            "--body",
            body.trim(),
        ];
        if let Some(ref b) = base_trimmed {
            args.push("--base");
            args.push(b);
        }
        if draft {
            args.push("--draft");
        }
        run_cli("gh", &args, cwd)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_pr_merge<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Option<tracker::stacks::Target>,
    folder: String,
    number: u64,
    auto_merge: bool,
    method: Option<String>,
    expected_head_sha: Option<String>,
) -> Result<String, String> {
    if let Some(receipt) = tracker::stacks::single(
        &webview,
        target,
        &folder,
        number,
        tracker::stacks::SingleAction::Merge { auto: auto_merge, method: method.as_deref() },
        expected_head_sha.as_deref(),
    )
    .await?
    {
        return Ok(receipt);
    }
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let _write = super::write_guard::CheckoutWrite::acquire(cwd)?;
        let num = number.to_string();
        let forge = detect_forge(cwd);
        if forge != "github" && (expected_head_sha.is_some() || method.is_some()) {
            return Err("The repository changed. Refresh the pull request.".into());
        }
        match forge {
            "gitlab" => {
                if auto_merge {
                    run_cli(
                        "glab",
                        &["mr", "merge", &num, "--when-pipeline-succeeds"],
                        cwd,
                    )
                } else {
                    run_cli("glab", &["mr", "merge", &num, "--yes"], cwd)
                }
            }
            "bitbucket" => run_cli("bb", &["pr", "merge", &num], cwd),
            _ => {
                let key = super::review::enterprise_key(cwd)?;
                let mut args = super::review::merge_args(
                    &num,
                    auto_merge,
                    method.as_deref(),
                    expected_head_sha.as_deref(),
                )?;
                args.extend(["--repo", &key]);
                run_cli("gh", &args, cwd)
            }
        }
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_issue_list(
    folder: String,
    state: Option<String>,
) -> Result<Vec<ForgeIssue>, String> {
    let folder_for_detect = folder.clone();
    let (forge, remote_url) = tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder_for_detect)?;
        let forge = detect_forge(cwd);
        let url = run_cli("git", &["remote", "get-url", "origin"], cwd).unwrap_or_default();
        Ok::<(&'static str, String), String>((forge, url))
    })
    .await
    .map_err(|err| err.to_string())??;

    if forge == "bitbucket" {
        return fetch_bitbucket_issues_rest(&remote_url).await;
    }

    let state_filter = match state.as_deref() {
        Some("closed") => "closed",
        Some("all") => "all",
        _ => "open",
    };

    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let raw = match forge {
            "gitlab" => glab_list(cwd, "issue", state_filter)?,
            "tea" => run_cli("tea", &["issues", "list", "-o", "json"], cwd)?,
            _ => run_cli(
                "gh",
                &[
                    "issue",
                    "list",
                    "--state",
                    state_filter,
                    "--limit",
                    "50",
                    "--json",
                    GH_ISSUE_FIELDS,
                ],
                cwd,
            )?,
        };
        let items: Vec<serde_json::Value> =
            serde_json::from_str(&raw).map_err(|err| format!("Couldn't parse issues: {err}"))?;
        Ok(parse_issues(items))
    })
    .await
    .map_err(|err| err.to_string())?
}

fn parse_issues(items: Vec<serde_json::Value>) -> Vec<ForgeIssue> {
    let mut issues = Vec::with_capacity(items.len());
    for item in items {
        let number = item["number"]
            .as_u64()
            .or_else(|| item["iid"].as_u64())
            .unwrap_or(0);
        let title = item["title"].as_str().unwrap_or("").to_owned();
        let state = item["state"].as_str().unwrap_or("open").to_owned();
        let author = item["author"]["login"]
            .as_str()
            .or_else(|| item["author"]["username"].as_str())
            .unwrap_or("")
            .to_owned();
        let url = item["url"]
            .as_str()
            .or_else(|| item["web_url"].as_str())
            .unwrap_or("")
            .to_owned();
        let (labels, label_colors) = parse_labels_and_colors(&item);
        let body = item["body"]
            .as_str()
            .or_else(|| item["description"].as_str())
            .unwrap_or("")
            .to_owned();
        let created_at = item["createdAt"]
            .as_str()
            .or_else(|| item["created_at"].as_str())
            .unwrap_or("")
            .to_owned();
        let updated_at = item["updatedAt"]
            .as_str()
            .or_else(|| item["updated_at"].as_str())
            .unwrap_or("")
            .to_owned();
        let assignees = item["assignees"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| {
                        a["login"]
                            .as_str()
                            .or_else(|| a["username"].as_str())
                            .or_else(|| a.as_str())
                            .map(str::to_owned)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let comments = item["comments"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .enumerate()
                    .map(|(idx, c)| ForgeIssueComment {
                        id: c["id"]
                            .as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| format!("comment-{number}-{idx}")),
                        author: c["author"]["login"]
                            .as_str()
                            .or_else(|| c["author"]["username"].as_str())
                            .unwrap_or("unknown")
                            .to_owned(),
                        body: c["body"].as_str().unwrap_or("").to_owned(),
                        created_at: c["createdAt"]
                            .as_str()
                            .or_else(|| c["created_at"].as_str())
                            .unwrap_or("")
                            .to_owned(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        issues.push(ForgeIssue {
            number,
            title,
            state,
            author,
            url,
            labels,
            label_colors,
            body,
            created_at,
            updated_at,
            assignees,
            comments,
        });
    }
    issues
}

#[tauri::command]
pub async fn repo_issue_comment(
    folder: String,
    number: u64,
    body: String,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let text = body.trim();
        if text.is_empty() {
            return Err("Comment cannot be empty.".into());
        }
        let num = number.to_string();
        match detect_forge(cwd) {
            "gitlab" => run_cli("glab", &["issue", "note", &num, "-m", text], cwd),
            _ => run_cli("gh", &["issue", "comment", &num, "--body", text], cwd),
        }
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_issue_set_state(
    folder: String,
    number: u64,
    state: String,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let num = number.to_string();
        let closing = state.eq_ignore_ascii_case("closed");
        match detect_forge(cwd) {
            "gitlab" => run_cli(
                "glab",
                &["issue", if closing { "close" } else { "reopen" }, &num],
                cwd,
            ),
            _ => run_cli(
                "gh",
                &["issue", if closing { "close" } else { "reopen" }, &num],
                cwd,
            ),
        }
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_issue_create(
    folder: String,
    title: String,
    body: String,
    labels: Vec<String>,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let clean_title = title.trim();
        if clean_title.is_empty() {
            return Err("Issue title is required.".into());
        }
        let mut args: Vec<&str> = vec![
            "issue",
            "create",
            "--title",
            clean_title,
            "--body",
            body.trim(),
        ];
        let joined_labels = labels
            .iter()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(",");
        if !joined_labels.is_empty() {
            args.push("--label");
            args.push(&joined_labels);
        }
        run_cli("gh", &args, cwd)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[cfg(test)]
mod tests {
    use super::bitbucket::parse_bitbucket_slug;
    use super::*;

    #[test]
    fn preserves_review_check_details_for_shared_clients() {
        let list = parse_github_checks(&serde_json::json!({"statusCheckRollup":[
            {"name":"CI","status":"COMPLETED","conclusion":"CANCELLED"},
            {"name":"CI","conclusion":"ACTION_REQUIRED"},
            {"context":"Build","state":"SUCCESS"},
            {"name":"Lint","status":"IN_PROGRESS","conclusion":""}
        ]}));
        assert_eq!(list.len(), 4);
        assert_eq!(list[0].provider_status.as_deref(), Some("CANCELLED"));
        assert_eq!(list[1].status, "pending");
        assert_eq!(list[1].provider_status.as_deref(), Some("ACTION_REQUIRED"));
        assert_eq!(list[2].status, "pass");
        assert_eq!(list[3].provider_status.as_deref(), Some("IN_PROGRESS"));
        let gitlab = parse_gitlab_checks(&serde_json::json!({"head_pipeline":{"status":"manual"}}));
        assert_eq!(gitlab[0].provider_status.as_deref(), Some("manual"));
    }

    #[test]
    fn splits_unified_patch_by_file() {
        let patch = "\
diff --git a/src/a.ts b/src/a.ts
--- a/src/a.ts
+++ b/src/a.ts
@@ -1,2 +1,3 @@
 const x = 1;
-const y = 2;
+const y = 3;
+const z = 4;
diff --git a/src/old.ts b/src/new.ts
--- a/src/old.ts
+++ b/src/new.ts
@@ -1 +1 @@
-a
+b
";
        let files = split_unified_patch(patch);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, "src/a.ts");
        assert_eq!(files[0].added, 2);
        assert_eq!(files[0].removed, 1);
        assert_eq!(files[1].path, "src/new.ts");
        assert_eq!(files[1].previous_path.as_deref(), Some("src/old.ts"));
    }

    #[test]
    fn parses_bitbucket_remote_urls() {
        assert_eq!(
            parse_bitbucket_slug("git@bitbucket.org:acme/widget.git"),
            Some(("acme".to_owned(), "widget".to_owned()))
        );
        assert_eq!(
            parse_bitbucket_slug("https://bitbucket.org/acme/widget.git"),
            Some(("acme".to_owned(), "widget".to_owned()))
        );
    }
}
