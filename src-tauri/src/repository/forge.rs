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
    pub status: String, // "pass" | "fail" | "pending"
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
    let path = Path::new(folder);
    if folder.is_empty() || !path.is_dir() {
        return Err("That folder does not exist.".into());
    }
    Ok(path)
}

fn augmented_cli_path() -> String {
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
            if err.contains("has no upstream branch")
                || err.contains("no upstream configured") =>
        {
            run_cli("git", &["push", "-u", "origin", "HEAD"], cwd)
        }
        Err(err) => Err(err),
    }
}

pub(crate) fn detect_forge(cwd: &Path) -> &'static str {
    let url = run_cli("git", &["remote", "get-url", "origin"], cwd)
        .unwrap_or_default()
        .to_lowercase();
    if url.contains("gitlab") {
        "gitlab"
    } else if url.contains("bitbucket") {
        "bitbucket"
    } else if url.contains("dev.azure.com") || url.contains("visualstudio.com") {
        "azure"
    } else if url.contains("codeberg.org") || url.contains("forgejo") || url.contains("gitea") {
        "tea"
    } else {
        "github"
    }
}

fn parse_bitbucket_slug(remote_url: &str) -> Option<(String, String)> {
    let trimmed = remote_url.trim().trim_end_matches('/').trim_end_matches(".git");
    // Handles git@bitbucket.org:workspace/repo and https://bitbucket.org/workspace/repo
    let after_host = if let Some(idx) = trimmed.find("bitbucket.org:") {
        &trimmed[idx + "bitbucket.org:".len()..]
    } else if let Some(idx) = trimmed.find("bitbucket.org/") {
        &trimmed[idx + "bitbucket.org/".len()..]
    } else {
        return None;
    };
    let mut parts = after_host.split('/').filter(|s| !s.is_empty());
    let workspace = parts.next()?.to_owned();
    let repo = parts.next()?.to_owned();
    Some((workspace, repo))
}

fn bitbucket_client_request(client: &reqwest::Client, url: &str) -> reqwest::RequestBuilder {
    let mut req = client.get(url);
    if let Ok(token) = std::env::var("BITBUCKET_TOKEN") {
        if !token.trim().is_empty() {
            req = req.bearer_auth(token.trim());
            return req;
        }
    }
    if let (Ok(user), Ok(pass)) = (
        std::env::var("BITBUCKET_USERNAME"),
        std::env::var("BITBUCKET_APP_PASSWORD"),
    ) {
        if !user.trim().is_empty() && !pass.trim().is_empty() {
            req = req.basic_auth(user.trim(), Some(pass.trim()));
        }
    }
    req
}

async fn fetch_bitbucket_prs_rest(remote_url: &str) -> Result<Vec<ForgePullRequest>, String> {
    let (workspace, repo) = parse_bitbucket_slug(remote_url)
        .ok_or_else(|| "Couldn't determine Bitbucket workspace/repository from origin URL.".to_owned())?;
    let client = reqwest::Client::new();
    let url = format!(
        "https://api.bitbucket.org/2.0/repositories/{workspace}/{repo}/pullrequests?state=OPEN&pagelen=50"
    );
    let resp = bitbucket_client_request(&client, &url)
        .send()
        .await
        .map_err(|err| format!("Bitbucket API request failed: {err}"))?;
    if !resp.status().is_success() {
        return Err(format!("Bitbucket API returned {}", resp.status()));
    }
    let payload: serde_json::Value = resp
        .json()
        .await
        .map_err(|err| format!("Couldn't parse Bitbucket PR response: {err}"))?;
    let values = payload["values"].as_array().cloned().unwrap_or_default();
    let mut prs = Vec::with_capacity(values.len());
    for item in values {
        let number = item["id"].as_u64().unwrap_or(0);
        let title = item["title"].as_str().unwrap_or("").to_owned();
        let state = item["state"].as_str().unwrap_or("OPEN").to_owned();
        let author = item["author"]["display_name"]
            .as_str()
            .or_else(|| item["author"]["nickname"].as_str())
            .unwrap_or("")
            .to_owned();
        let head_ref = item["source"]["branch"]["name"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let base_ref = item["destination"]["branch"]["name"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let pr_url = item["links"]["html"]["href"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let is_draft = item["draft"].as_bool().unwrap_or(false);

        let mut checks = Vec::new();
        if let Some(statuses_url) = item["links"]["statuses"]["href"].as_str() {
            if let Ok(s_resp) = bitbucket_client_request(&client, statuses_url).send().await {
                if let Ok(s_json) = s_resp.json::<serde_json::Value>().await {
                    if let Some(arr) = s_json["values"].as_array() {
                        for st in arr {
                            let state_str = st["state"].as_str().unwrap_or("").to_uppercase();
                            let status = match state_str.as_str() {
                                "SUCCESSFUL" => "pass",
                                "FAILED" | "STOPPED" => "fail",
                                _ => "pending",
                            };
                            checks.push(ForgePrCheck {
                                name: st["name"]
                                    .as_str()
                                    .or_else(|| st["key"].as_str())
                                    .unwrap_or("build")
                                    .to_owned(),
                                status: status.to_owned(),
                                url: st["url"].as_str().map(str::to_owned),
                            });
                        }
                    }
                }
            }
        }

        let mut review_comments = Vec::new();
        if let Some(comments_url) = item["links"]["comments"]["href"].as_str() {
            if let Ok(c_resp) = bitbucket_client_request(&client, comments_url).send().await {
                if let Ok(c_json) = c_resp.json::<serde_json::Value>().await {
                    if let Some(arr) = c_json["values"].as_array() {
                        for cm in arr.iter().take(20) {
                            let body = cm["content"]["raw"].as_str().unwrap_or("").trim();
                            if body.is_empty() {
                                continue;
                            }
                            review_comments.push(ForgePrReviewComment {
                                id: cm["id"].to_string(),
                                author: cm["user"]["display_name"]
                                    .as_str()
                                    .unwrap_or("")
                                    .to_owned(),
                                body: body.to_owned(),
                                path: cm["inline"]["path"].as_str().map(str::to_owned),
                                line: cm["inline"]["to"].as_u64().map(|n| n as u32),
                                created_at: cm["created_on"].as_str().map(str::to_owned),
                            });
                        }
                    }
                }
            }
        }

        let review_decision = item["participants"].as_array().and_then(|participants| {
            if participants
                .iter()
                .any(|p| p["state"].as_str() == Some("changes_requested"))
            {
                Some("CHANGES_REQUESTED".to_owned())
            } else if participants
                .iter()
                .any(|p| p["approved"].as_bool() == Some(true))
            {
                Some("APPROVED".to_owned())
            } else {
                None
            }
        });

        prs.push(ForgePullRequest {
            number,
            title,
            state,
            author,
            head_ref,
            base_ref,
            url: pr_url,
            is_draft,
            review_decision,
            checks,
            review_comments,
            body: item["description"].as_str().unwrap_or("").to_owned(),
            created_at: item["created_on"].as_str().unwrap_or("").to_owned(),
            updated_at: item["updated_on"].as_str().unwrap_or("").to_owned(),
            additions: 0,
            deletions: 0,
            changed_files: 0,
            labels: Vec::new(),
            label_colors: HashMap::new(),
        });
    }
    Ok(prs)
}

async fn fetch_bitbucket_issues_rest(remote_url: &str) -> Result<Vec<ForgeIssue>, String> {
    let (workspace, repo) = parse_bitbucket_slug(remote_url)
        .ok_or_else(|| "Couldn't determine Bitbucket workspace/repository from origin URL.".to_owned())?;
    let client = reqwest::Client::new();
    let url = format!(
        "https://api.bitbucket.org/2.0/repositories/{workspace}/{repo}/issues?pagelen=50"
    );
    let resp = bitbucket_client_request(&client, &url)
        .send()
        .await
        .map_err(|err| format!("Bitbucket API request failed: {err}"))?;
    if !resp.status().is_success() {
        return Err(format!("Bitbucket API returned {}", resp.status()));
    }
    let payload: serde_json::Value = resp
        .json()
        .await
        .map_err(|err| format!("Couldn't parse Bitbucket issues response: {err}"))?;
    let values = payload["values"].as_array().cloned().unwrap_or_default();
    let mut issues = Vec::with_capacity(values.len());
    for item in values {
        let mut labels = Vec::new();
        if let Some(kind) = item["kind"].as_str() {
            labels.push(kind.to_owned());
        }
        if let Some(priority) = item["priority"].as_str() {
            labels.push(priority.to_owned());
        }
        issues.push(ForgeIssue {
            number: item["id"].as_u64().unwrap_or(0),
            title: item["title"].as_str().unwrap_or("").to_owned(),
            state: item["state"].as_str().unwrap_or("open").to_owned(),
            author: item["reporter"]["display_name"]
                .as_str()
                .unwrap_or("")
                .to_owned(),
            url: item["links"]["html"]["href"]
                .as_str()
                .unwrap_or("")
                .to_owned(),
            labels,
            label_colors: HashMap::new(),
            body: item["content"]["raw"].as_str().unwrap_or("").to_owned(),
            created_at: item["created_on"].as_str().unwrap_or("").to_owned(),
            updated_at: item["updated_on"].as_str().unwrap_or("").to_owned(),
            assignees: item["assignee"]["display_name"]
                .as_str()
                .map(|s| vec![s.to_owned()])
                .unwrap_or_default(),
            comments: Vec::new(),
        });
    }
    Ok(issues)
}

pub(crate) fn split_unified_patch(patch: &str) -> Vec<GitDiffFile> {
    let mut files = Vec::new();
    let mut current_lines: Vec<&str> = Vec::new();

    let flush = |lines: &mut Vec<&str>, out: &mut Vec<GitDiffFile>| {
        if lines.is_empty() {
            return;
        }
        let mut path = String::new();
        let mut previous_path: Option<String> = None;
        let mut added: u32 = 0;
        let mut removed: u32 = 0;

        for line in lines.iter() {
            if let Some(rest) = line.strip_prefix("diff --git ") {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() >= 2 {
                    let a = parts[0].trim_start_matches("a/").trim_matches('"');
                    let b = parts[1].trim_start_matches("b/").trim_matches('"');
                    path = b.to_owned();
                    if a != b {
                        previous_path = Some(a.to_owned());
                    }
                }
            } else if let Some(rest) = line.strip_prefix("+++ b/") {
                let cleaned = rest.trim().trim_matches('"');
                if !cleaned.is_empty() && cleaned != "/dev/null" {
                    path = cleaned.to_owned();
                }
            } else if let Some(rest) = line.strip_prefix("--- a/") {
                let cleaned = rest.trim().trim_matches('"');
                if !cleaned.is_empty() && cleaned != "/dev/null" && !path.is_empty() && cleaned != path {
                    previous_path = Some(cleaned.to_owned());
                }
            } else if line.starts_with('+') && !line.starts_with("+++") {
                added += 1;
            } else if line.starts_with('-') && !line.starts_with("---") {
                removed += 1;
            }
        }

        if !path.is_empty() {
            let chunk = lines.join("\n") + "\n";
            out.push(GitDiffFile {
                path,
                previous_path,
                added,
                removed,
                patch: chunk,
            });
        }
        lines.clear();
    };

    for line in patch.lines() {
        if line.starts_with("diff --git ") {
            flush(&mut current_lines, &mut files);
        }
        current_lines.push(line);
    }
    flush(&mut current_lines, &mut files);
    files
}

fn default_base_branch(cwd: &Path) -> String {
    run_cli(
        "git",
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
        cwd,
    )
    .ok()
    .and_then(|s| s.trim().strip_prefix("origin/").map(str::to_owned))
    .unwrap_or_else(|| "main".to_owned())
}

#[tauri::command]
pub async fn repo_git_diff_base(
    folder: String,
    base_ref: Option<String>,
) -> Result<GitPatchDiff, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let requested = base_ref
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('-'))
            .map(str::to_owned)
            .unwrap_or_else(|| default_base_branch(cwd));

        let range_primary = format!("{requested}...HEAD");
        let mut patch = run_cli("git", &["diff", "--unified=3", &range_primary], cwd)
            .or_else(|_| {
                let origin_range = format!("origin/{requested}...HEAD");
                run_cli("git", &["diff", "--unified=3", &origin_range], cwd)
            })
            .or_else(|_| {
                let two_dot = format!("{requested}..HEAD");
                run_cli("git", &["diff", "--unified=3", &two_dot], cwd)
            })?;

        let mut ref_label = requested;
        if patch.trim().is_empty() {
            if let Ok(working) = run_cli("git", &["diff", "--unified=3", "HEAD"], cwd) {
                if !working.trim().is_empty() {
                    patch = working;
                    ref_label = "working tree".to_owned();
                }
            }
        }

        let files = split_unified_patch(&patch);
        Ok(GitPatchDiff {
            ref_label,
            patch,
            files,
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_commit_diff(folder: String, sha: String) -> Result<GitPatchDiff, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let clean = sha.trim();
        if clean.is_empty()
            || clean.starts_with('-')
            || !clean
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '^' | '~' | '.' | '-' | '_' | '/'))
        {
            return Err("Invalid commit SHA.".into());
        }
        let patch = run_cli("git", &["show", "--format=", "--patch", clean], cwd)?;
        let files = split_unified_patch(&patch);
        Ok(GitPatchDiff {
            ref_label: clean.to_owned(),
            patch,
            files,
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_commits(folder: String, limit: Option<u32>) -> Result<Vec<GitCommitItem>, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let cap = limit.unwrap_or(100).clamp(1, 100).to_string();
        let out = run_cli(
            "git",
            &[
                "log",
                "-n",
                &cap,
                "--pretty=format:%H%x1f%h%x1f%s%x1f%an%x1f%aI",
            ],
            cwd,
        )?;
        let mut commits = Vec::new();
        for line in out.lines() {
            let parts: Vec<&str> = line.split('\x1f').collect();
            if parts.len() == 5 {
                commits.push(GitCommitItem {
                    sha: parts[0].to_owned(),
                    short_sha: parts[1].to_owned(),
                    subject: parts[2].to_owned(),
                    author: parts[3].to_owned(),
                    date_iso: parts[4].to_owned(),
                });
            }
        }
        Ok(commits)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_commit_and_push(
    folder: String,
    message: String,
    push: bool,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let msg = message.trim();
        if msg.is_empty() {
            return Err("Write a commit message first.".into());
        }
        let has_staged = run_cli("git", &["diff", "--cached", "--name-only"], cwd)
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        if !has_staged {
            run_cli("git", &["add", "-A"], cwd)?;
        }
        let commit_out = run_cli("git", &["commit", "-m", msg], cwd)?;
        if push {
            push_with_upstream_fallback(cwd)?;
        }
        Ok(commit_out)
    })
    .await
    .map_err(|err| err.to_string())?
}

fn parse_github_checks(item: &serde_json::Value) -> Vec<ForgePrCheck> {
    let mut checks = Vec::new();
    let Some(rollup) = item["statusCheckRollup"].as_array() else {
        return checks;
    };
    for entry in rollup {
        let name = entry["name"]
            .as_str()
            .or_else(|| entry["context"].as_str())
            .unwrap_or("check")
            .to_owned();
        let raw_status = entry["conclusion"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| entry["state"].as_str())
            .or_else(|| entry["status"].as_str())
            .unwrap_or("PENDING")
            .to_uppercase();
        let status = match raw_status.as_str() {
            "SUCCESS" | "NEUTRAL" | "SKIPPED" => "pass",
            "FAILURE" | "ERROR" | "TIMED_OUT" | "CANCELLED" | "ACTION_REQUIRED" | "STARTUP_FAILURE" => {
                "fail"
            }
            _ => "pending",
        };
        let url = entry["detailsUrl"]
            .as_str()
            .or_else(|| entry["targetUrl"].as_str())
            .map(str::to_owned);
        checks.push(ForgePrCheck {
            name,
            status: status.to_owned(),
            url,
        });
    }
    checks
}

fn parse_github_review_comments(item: &serde_json::Value) -> Vec<ForgePrReviewComment> {
    let mut comments = Vec::new();
    if let Some(reviews) = item["reviews"].as_array() {
        for (idx, review) in reviews.iter().enumerate() {
            let body = review["body"].as_str().unwrap_or("").trim();
            if body.is_empty() {
                continue;
            }
            comments.push(ForgePrReviewComment {
                id: review["id"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("review-{idx}")),
                author: review["author"]["login"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned(),
                body: body.to_owned(),
                path: None,
                line: None,
                created_at: review["submittedAt"].as_str().map(str::to_owned),
            });
        }
    }
    if let Some(arr) = item["comments"].as_array() {
        for (idx, comment) in arr.iter().take(20).enumerate() {
            let body = comment["body"].as_str().unwrap_or("").trim();
            if body.is_empty() {
                continue;
            }
            comments.push(ForgePrReviewComment {
                id: comment["id"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("comment-{idx}")),
                author: comment["author"]["login"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned(),
                body: body.to_owned(),
                path: comment["path"].as_str().map(str::to_owned),
                line: comment["line"].as_u64().map(|n| n as u32),
                created_at: comment["createdAt"].as_str().map(str::to_owned),
            });
        }
    }
    comments
}

fn parse_gitlab_checks(item: &serde_json::Value) -> Vec<ForgePrCheck> {
    let mut checks = Vec::new();
    if let Some(pipeline) = item["head_pipeline"].as_object() {
        let state = pipeline
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("pending")
            .to_lowercase();
        let status = match state.as_str() {
            "success" => "pass",
            "failed" | "canceled" => "fail",
            _ => "pending",
        };
        checks.push(ForgePrCheck {
            name: "GitLab pipeline".to_owned(),
            status: status.to_owned(),
            url: pipeline
                .get("web_url")
                .and_then(|v| v.as_str())
                .map(str::to_owned),
        });
    }
    checks
}

fn parse_labels_and_colors(item: &serde_json::Value) -> (Vec<String>, HashMap<String, String>) {
    let mut labels = Vec::new();
    let mut colors = HashMap::new();
    if let Some(arr) = item["labels"].as_array() {
        for l in arr {
            if let Some(name) = l["name"].as_str().or_else(|| l.as_str()) {
                labels.push(name.to_owned());
                if let Some(color) = l["color"].as_str().filter(|c| !c.trim().is_empty()) {
                    colors.insert(name.to_owned(), color.trim().to_owned());
                }
            }
        }
    }
    (labels, colors)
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
                        number: item["id"].as_u64().or_else(|| item["number"].as_u64()).unwrap_or(0),
                        title: item["title"].as_str().unwrap_or("").to_owned(),
                        state: item["state"].as_str().unwrap_or("OPEN").to_owned(),
                        author: item["author"]["display_name"]
                            .as_str()
                            .or_else(|| item["author"]["nickname"].as_str())
                            .unwrap_or("")
                            .to_owned(),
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
            "gitlab" => run_cli("glab", &["mr", "list", "-F", "json"], cwd)?,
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
                    "number,title,state,author,headRefName,baseRefName,url,isDraft,reviewDecision,statusCheckRollup,reviews,comments,body,createdAt,updatedAt,additions,deletions,changedFiles,labels",
                ],
                cwd,
            )?,
        };
        let items: Vec<serde_json::Value> =
            serde_json::from_str(&raw).map_err(|err| format!("Couldn't parse PR list: {err}"))?;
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
        Ok(prs)
    })
    .await
    .map_err(|err| err.to_string())?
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
pub async fn repo_pr_comment(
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
        let clean_title = title.trim();
        if clean_title.is_empty() {
            return Err("Pull request title is required.".into());
        }
        let base_trimmed = base
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('-'))
            .map(str::to_owned);
        let mut args: Vec<&str> = vec!["pr", "create", "--title", clean_title, "--body", body.trim()];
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
pub async fn repo_git_status(folder: String) -> Result<GitRepoStatus, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let raw = run_cli("git", &["status", "--porcelain=v2", "--branch"], cwd)?;
        let mut branch = String::new();
        let mut upstream = None;
        let mut ahead = 0u32;
        let mut behind = 0u32;
        let mut staged = Vec::new();
        let mut unstaged = Vec::new();
        let mut untracked = Vec::new();

        for line in raw.lines() {
            if let Some(rest) = line.strip_prefix("# branch.head ") {
                branch = rest.trim().to_owned();
            } else if let Some(rest) = line.strip_prefix("# branch.upstream ") {
                upstream = Some(rest.trim().to_owned());
            } else if let Some(rest) = line.strip_prefix("# branch.ab ") {
                let mut parts = rest.split_whitespace();
                if let Some(a) = parts.next().and_then(|s| s.strip_prefix('+')) {
                    ahead = a.parse().unwrap_or(0);
                }
                if let Some(b) = parts.next().and_then(|s| s.strip_prefix('-')) {
                    behind = b.parse().unwrap_or(0);
                }
            } else if let Some(path) = line.strip_prefix("? ") {
                untracked.push(path.to_owned());
            } else if line.starts_with("1 ") || line.starts_with("2 ") {
                let is_rename = line.starts_with("2 ");
                let mut parts = line.splitn(if is_rename { 10 } else { 9 }, ' ');
                let _kind = parts.next();
                let xy = parts.next().unwrap_or("..");
                let path_field = parts.last().unwrap_or("");
                let path = if is_rename {
                    path_field.split('\t').next().unwrap_or(path_field)
                } else {
                    path_field
                };
                let mut chars = xy.chars();
                let x = chars.next().unwrap_or('.');
                let y = chars.next().unwrap_or('.');
                if x != '.' {
                    staged.push(GitStatusEntry {
                        path: path.to_owned(),
                        status: x.to_string(),
                    });
                }
                if y != '.' {
                    unstaged.push(GitStatusEntry {
                        path: path.to_owned(),
                        status: y.to_string(),
                    });
                }
            } else if line.starts_with("u ") {
                let path = line.splitn(11, ' ').last().unwrap_or("");
                if !path.is_empty() {
                    unstaged.push(GitStatusEntry {
                        path: path.to_owned(),
                        status: "U".to_owned(),
                    });
                }
            }
        }
        Ok(GitRepoStatus {
            branch,
            upstream,
            ahead,
            behind,
            staged,
            unstaged,
            untracked,
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

fn synthetic_untracked_patch(cwd: &Path, rel: &str) -> Option<GitDiffFile> {
    let full = cwd.join(rel);
    let meta = std::fs::metadata(&full).ok()?;
    if !meta.is_file() || meta.len() > 256 * 1024 {
        return None;
    }
    let bytes = std::fs::read(&full).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let lines: Vec<&str> = text.lines().collect();
    let count = lines.len();
    let mut patch = format!(
        "diff --git a/{rel} b/{rel}\nnew file mode 100644\n--- /dev/null\n+++ b/{rel}\n@@ -0,0 +1,{count} @@\n"
    );
    for l in &lines {
        patch.push('+');
        patch.push_str(l);
        patch.push('\n');
    }
    Some(GitDiffFile {
        path: rel.to_owned(),
        previous_path: None,
        added: count as u32,
        removed: 0,
        patch,
    })
}

#[tauri::command]
pub async fn repo_git_working_diff(
    folder: String,
    scope: String,
    base_ref: Option<String>,
) -> Result<GitPatchDiff, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let (ref_label, patch, include_untracked) = match scope.as_str() {
            "staged" => (
                "staged".to_owned(),
                run_cli("git", &["diff", "--unified=3", "--cached"], cwd)?,
                false,
            ),
            "unstaged" => (
                "unstaged".to_owned(),
                run_cli("git", &["diff", "--unified=3"], cwd)?,
                true,
            ),
            "base" => {
                let requested = base_ref
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && !s.starts_with('-'))
                    .map(str::to_owned)
                    .unwrap_or_else(|| default_base_branch(cwd));
                let range = format!("{requested}...HEAD");
                let p = run_cli("git", &["diff", "--unified=3", &range], cwd)
                    .or_else(|_| {
                        run_cli("git", &["diff", "--unified=3", &format!("origin/{requested}...HEAD")], cwd)
                    })
                    .unwrap_or_default();
                (requested, p, false)
            }
            _ => (
                "working tree".to_owned(),
                run_cli("git", &["diff", "--unified=3", "HEAD"], cwd)
                    .or_else(|_| run_cli("git", &["diff", "--unified=3"], cwd))?,
                true,
            ),
        };
        let mut files = split_unified_patch(&patch);
        let mut full_patch = patch;
        if include_untracked {
            if let Ok(raw) = run_cli("git", &["ls-files", "--others", "--exclude-standard"], cwd) {
                for rel in raw.lines().filter(|l| !l.trim().is_empty()).take(50) {
                    if !files.iter().any(|f| f.path == rel) {
                        if let Some(f) = synthetic_untracked_patch(cwd, rel) {
                            full_patch.push_str(&f.patch);
                            files.push(f);
                        }
                    }
                }
            }
        }
        Ok(GitPatchDiff {
            ref_label,
            patch: full_patch,
            files,
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_stage(folder: String, paths: Vec<String>) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        if paths.is_empty() {
            return run_cli("git", &["add", "-A"], cwd);
        }
        let mut args: Vec<&str> = vec!["add", "--"];
        for p in &paths {
            args.push(p.as_str());
        }
        run_cli("git", &args, cwd)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_unstage(folder: String, paths: Vec<String>) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        if paths.is_empty() {
            return run_cli("git", &["reset", "HEAD"], cwd)
                .or_else(|_| run_cli("git", &["rm", "--cached", "-r", "."], cwd));
        }
        let mut args: Vec<&str> = vec!["reset", "HEAD", "--"];
        for p in &paths {
            args.push(p.as_str());
        }
        run_cli("git", &args, cwd).or_else(|_| {
            let mut rm_args: Vec<&str> = vec!["rm", "--cached", "--"];
            for p in &paths {
                rm_args.push(p.as_str());
            }
            run_cli("git", &rm_args, cwd)
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_discard(
    folder: String,
    path: String,
    untracked: bool,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let clean = path.trim();
        if clean.is_empty() || clean.starts_with('/') || clean.contains("..") {
            return Err("Invalid file path.".into());
        }
        if untracked {
            let target = cwd.join(clean);
            if target.is_file() {
                std::fs::remove_file(&target).map_err(|err| err.to_string())?;
            }
            return Ok(String::new());
        }
        run_cli("git", &["checkout", "--", clean], cwd)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_push(folder: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        push_with_upstream_fallback(cwd)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_pull(folder: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        run_cli("git", &["pull", "--ff-only"], cwd)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_pr_merge(folder: String, number: u64, auto_merge: bool) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let num = number.to_string();
        match detect_forge(cwd) {
            "gitlab" => {
                if auto_merge {
                    run_cli("glab", &["mr", "merge", &num, "--when-pipeline-succeeds"], cwd)
                } else {
                    run_cli("glab", &["mr", "merge", &num, "--yes"], cwd)
                }
            }
            "bitbucket" => run_cli("bb", &["pr", "merge", &num], cwd),
            _ => {
                if auto_merge {
                    run_cli("gh", &["pr", "merge", &num, "--auto", "--squash"], cwd)
                } else {
                    run_cli("gh", &["pr", "merge", &num, "--squash"], cwd)
                }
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
            "gitlab" => run_cli("glab", &["issue", "list", "-F", "json"], cwd)?,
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
                    "number,title,state,author,url,labels,body,createdAt,updatedAt,assignees,comments",
                ],
                cwd,
            )?,
        };
        let items: Vec<serde_json::Value> =
            serde_json::from_str(&raw).map_err(|err| format!("Couldn't parse issues: {err}"))?;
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
        Ok(issues)
    })
    .await
    .map_err(|err| err.to_string())?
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
        let mut args: Vec<&str> = vec!["issue", "create", "--title", clean_title, "--body", body.trim()];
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoRemoteInfo {
    pub root: String,
    pub url: String,
    pub default_branch: String,
}

fn repo_folder_name_from_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    let tail = trimmed
        .rsplit(['/', ':'])
        .next()
        .unwrap_or("repository")
        .trim_end_matches(".git");
    let clean: String = tail
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    if clean.is_empty() || clean == "." || clean == ".." {
        "repository".to_owned()
    } else {
        clean
    }
}

#[tauri::command]
pub async fn repo_git_remote_info(folder: String) -> Result<RepoRemoteInfo, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let root = run_cli("git", &["rev-parse", "--show-toplevel"], cwd)?
            .trim()
            .to_owned();
        let url = run_cli("git", &["remote", "get-url", "origin"], cwd)?
            .trim()
            .to_owned();
        let default_branch = run_cli(
            "git",
            &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
            cwd,
        )
        .ok()
        .and_then(|s| {
            let trimmed = s.trim();
            trimmed.strip_prefix("origin/").map(str::to_owned)
        })
        .or_else(|| {
            run_cli("git", &["rev-parse", "--abbrev-ref", "HEAD"], cwd)
                .ok()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty() && s != "HEAD")
        })
        .unwrap_or_else(|| "main".to_owned());
        Ok(RepoRemoteInfo {
            root,
            url,
            default_branch,
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_clone(
    url: String,
    parent_folder: String,
    directory_name: Option<String>,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let trimmed_url = url.trim();
        if trimmed_url.is_empty() || trimmed_url.starts_with('-') {
            return Err("Invalid repository URL.".into());
        }
        let parent = validate_folder(&parent_folder)?;
        let name = directory_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.contains('/') && !s.contains('\\') && *s != "." && *s != "..")
            .map(str::to_owned)
            .unwrap_or_else(|| repo_folder_name_from_url(trimmed_url));
        let target = parent.join(&name);
        if target.exists() {
            return Err(format!("Destination already exists: {}", target.display()));
        }
        let target_str = target.to_string_lossy().into_owned();
        run_cli("git", &["clone", "--", trimmed_url, &target_str], parent)?;
        Ok(target_str)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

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
