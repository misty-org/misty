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
pub struct ForgePullRequest {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub author: String,
    pub head_ref: String,
    pub base_ref: String,
    pub url: String,
    pub is_draft: bool,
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
}

fn validate_folder(folder: &str) -> Result<&Path, String> {
    let path = Path::new(folder);
    if folder.is_empty() || !path.is_dir() {
        return Err("That folder does not exist.".into());
    }
    Ok(path)
}

fn run_cli(program: &str, args: &[&str], cwd: &Path) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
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

fn detect_forge(cwd: &Path) -> &'static str {
    let url = run_cli("git", &["remote", "get-url", "origin"], cwd)
        .unwrap_or_default()
        .to_lowercase();
    if url.contains("gitlab") {
        "gitlab"
    } else if url.contains("dev.azure.com") || url.contains("visualstudio.com") {
        "azure"
    } else if url.contains("codeberg.org") || url.contains("forgejo") || url.contains("gitea") {
        "tea"
    } else {
        "github"
    }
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
        run_cli("git", &["add", "-A"], cwd)?;
        let commit_out = run_cli("git", &["commit", "-m", msg], cwd)?;
        if push {
            run_cli("git", &["push"], cwd)?;
        }
        Ok(commit_out)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_pr_list(folder: String) -> Result<Vec<ForgePullRequest>, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let forge = detect_forge(cwd);
        let raw = match forge {
            "gitlab" => run_cli("glab", &["mr", "list", "-F", "json"], cwd)?,
            "tea" => run_cli("tea", &["pr", "list", "-o", "json"], cwd)?,
            "azure" => run_cli("az", &["repos", "pr", "list", "-o", "json"], cwd)?,
            _ => run_cli(
                "gh",
                &[
                    "pr",
                    "list",
                    "--limit",
                    "50",
                    "--json",
                    "number,title,state,author,headRefName,baseRefName,url,isDraft",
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
            prs.push(ForgePullRequest {
                number,
                title,
                state,
                author,
                head_ref,
                base_ref,
                url,
                is_draft,
            });
        }
        Ok(prs)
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
pub async fn repo_issue_list(folder: String) -> Result<Vec<ForgeIssue>, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let forge = detect_forge(cwd);
        let raw = match forge {
            "gitlab" => run_cli("glab", &["issue", "list", "-F", "json"], cwd)?,
            "tea" => run_cli("tea", &["issues", "list", "-o", "json"], cwd)?,
            _ => run_cli(
                "gh",
                &[
                    "issue",
                    "list",
                    "--limit",
                    "50",
                    "--json",
                    "number,title,state,author,url,labels",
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
            let labels = item["labels"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|l| l["name"].as_str().or_else(|| l.as_str()).map(str::to_owned))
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
            });
        }
        Ok(issues)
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
