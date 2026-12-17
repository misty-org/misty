// Adapted from Orca src/main/github/client/check/{check-job-log-download,
// rerun-pr-checks}.ts. MIT, Copyright (c) 2026 Lovecast Inc., see NOTICE.
// The renderer can select a check and a job, never a CLI argument or endpoint.
mod logs;

use super::*;
use crate::repository::write_guard::CheckoutWrite;
use std::path::PathBuf;

const STALE: &str = "The pull request, check or job changed. Refresh checks before trying again.";
const RERUN_UNKNOWN: &str = "Could not confirm the retry. Check the provider before trying again.";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckTarget {
    account: String,
    folder: String,
    remote: String,
    number: u64,
    url: String,
    head_sha: String,
    name: String,
    check_url: String,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Job {
    id: u64,
    name: String,
    state: String,
    failed_steps: Vec<String>,
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Viewer {
    id: u64,
    login: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckDetails {
    jobs: Vec<Job>,
    has_more: bool,
    viewer: Option<Viewer>,
    selected: Option<u64>,
    excerpt: Option<logs::Excerpt>,
    log_unavailable: bool,
}

#[derive(PartialEq, Debug)]
struct Source {
    key: String,
    run: u64,
    job: Option<u64>,
    gitlab: bool,
}

fn positive(text: &str) -> Option<u64> {
    let id = text.parse::<u64>().ok()?;
    ((1..=9007199254740991).contains(&id) && text == id.to_string()).then_some(id)
}

fn source(key: &str, t: &CheckTarget, pr: &ForgePullRequest) -> Result<Source, &'static str> {
    let gitlab = key.starts_with("gitlab.com/");
    let head = if gitlab {
        &pr.ci_head_sha
    } else {
        &pr.head_sha
    };
    if t.head_sha.len() != 40
        || !t.head_sha.bytes().all(|v| v.is_ascii_hexdigit())
        || head.as_deref() != Some(t.head_sha.as_str())
        || pr.number != t.number
        || pr.url != t.url
        || pr
            .checks
            .iter()
            .filter(|check| {
                check.name == t.name && check.url.as_deref() == Some(t.check_url.as_str())
            })
            .count()
            != 1
    {
        return Err(STALE);
    }
    // Accept only the provider's canonical project paths. In particular a
    // status supplied by a third-party check may point to another repository.
    let href = t.check_url.to_ascii_lowercase();
    let base = format!("https://{}/", key.to_ascii_lowercase());
    let parts = href
        .strip_prefix(&base)
        .ok_or(STALE)?
        .split('/')
        .collect::<Vec<_>>();
    let (run, job) = match parts.as_slice() {
        ["actions", "runs", run, "job", id] if !gitlab => (*run, Some(positive(id).ok_or(STALE)?)),
        ["actions", "runs", run] if !gitlab => (*run, None),
        ["-", "pipelines", run] if gitlab => (*run, None),
        _ => return Err(STALE),
    };
    Ok(Source {
        key: key.to_owned(),
        run: positive(run).ok_or(STALE)?,
        job,
        gitlab,
    })
}

impl Source {
    fn prefix(&self) -> String {
        let (_, path) = self.key.split_once('/').expect("validated forge key");
        if self.gitlab {
            format!("projects/{}", path.replace('/', "%2F"))
        } else {
            format!("repos/{path}/actions")
        }
    }
    fn jobs_path(&self) -> String {
        let prefix = self.prefix();
        if self.gitlab {
            format!("{prefix}/pipelines/{}/jobs?per_page=100", self.run)
        } else {
            format!("{prefix}/runs/{}/jobs?per_page=100&filter=latest", self.run)
        }
    }
    fn job_path(&self, id: u64, retry: bool) -> String {
        let action = match (self.gitlab, retry) {
            (true, true) => "retry",
            (true, false) => "trace",
            (false, true) => "rerun",
            (false, false) => "logs",
        };
        format!("{}/jobs/{id}/{action}", self.prefix())
    }
    fn provider(&self) -> (&'static str, &'static str) {
        if self.gitlab {
            ("glab", "gitlab.com")
        } else {
            ("gh", "github.com")
        }
    }
    async fn query(&self, cwd: &Path, resource: &str) -> Result<Value, &'static str> {
        let (program, host) = self.provider();
        let raw = cli(program, &["api", "--hostname", host, resource], cwd).await?;
        serde_json::from_str(&raw).map_err(|_| UNAVAILABLE)
    }
    async fn viewer(&self, cwd: &Path) -> Option<Viewer> {
        let user = self.query(cwd, "user").await.ok()?;
        let login = user[if self.gitlab { "username" } else { "login" }].as_str()?;
        if login.is_empty() || login.len() > 128 || login.chars().any(|c| c.is_control()) {
            return None;
        }
        Some(Viewer {
            id: user["id"].as_u64()?,
            login: login.into(),
        })
    }
    fn parse_jobs(&self, raw: &Value, sha: &str) -> Result<(Vec<Job>, bool), &'static str> {
        let rows = if self.gitlab { raw } else { &raw["jobs"] }
            .as_array()
            .ok_or(UNAVAILABLE)?;
        if rows.len() > 100 {
            return Err(UNAVAILABLE);
        }
        let mut jobs = Vec::new();
        for row in rows {
            let id = row["id"]
                .as_u64()
                .filter(|id| (1..=9007199254740991).contains(id))
                .ok_or(STALE)?;
            if self.job.is_some_and(|only| id != only) {
                continue;
            }
            let (run, head) = if self.gitlab {
                (&row["pipeline"]["id"], &row["pipeline"]["sha"])
            } else {
                (&row["run_id"], &row["head_sha"])
            };
            if run.as_u64() != Some(self.run)
                || head.as_str() != Some(sha)
                || jobs.iter().any(|job: &Job| job.id == id)
            {
                return Err(STALE);
            }
            let name = row["name"]
                .as_str()
                .filter(|name| !name.is_empty() && name.len() <= 1024)
                .ok_or(STALE)?;
            let state = row["conclusion"]
                .as_str()
                .or_else(|| row["status"].as_str())
                .ok_or(STALE)?;
            let failed_steps = row["steps"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|s| s["conclusion"] == "failure" || s["conclusion"] == "timed_out")
                .filter_map(|s| s["name"].as_str())
                .take(10)
                .map(|step| step.chars().take(200).collect())
                .collect();
            jobs.push(Job {
                id,
                name: name.into(),
                state: state.into(),
                failed_steps,
            })
        }
        if jobs.is_empty() {
            return Err(STALE);
        }
        // Stable severity ordering, as in Orca's check rows.
        jobs.sort_by_key(|job| !retryable(&job.state));
        let more = self.job.is_none()
            && (rows.len() == 100 || raw["total_count"].as_u64().is_some_and(|n| n > 100));
        Ok((jobs, more))
    }
}

fn retryable(state: &str) -> bool {
    matches!(
        state,
        "failure" | "failed" | "cancelled" | "canceled" | "timed_out"
    )
}

async fn scope<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    target: &CheckTarget,
) -> Result<(PathBuf, String), String> {
    let path = crate::project::workspace_folder(webview, &target.account, &target.folder).await?;
    let key = origin(&path, Some(&target.remote))?;
    verify_identity(&key, Kind::Prs, target.number, &target.url)?;
    Ok((path, key))
}

async fn lookup(
    cwd: &Path,
    key: &str,
    target: &CheckTarget,
    filter: Filter,
) -> Result<Source, &'static str> {
    let item = Item {
        number: target.number,
        url: target.url.clone(),
    };
    let TrackerResult::PullRequest(pr) = detail::read(cwd, key, Kind::Prs, filter, &item).await?
    else {
        return Err(STALE);
    };
    source(key, target, &pr)
}

#[tauri::command]
pub async fn repo_pr_check_details<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: CheckTarget,
    job_id: Option<u64>,
) -> Result<CheckDetails, String> {
    let original = scope(&webview, &target).await?;
    let cwd = neutral_dir()?;
    let ci = lookup(&cwd, &original.1, &target, Filter::All).await?;
    let doc = ci.query(&cwd, &ci.jobs_path()).await?;
    let (jobs, has_more) = ci.parse_jobs(&doc, &target.head_sha)?;
    let selected = job_id.or_else(|| (jobs.len() == 1).then(|| jobs[0].id));
    if selected.is_some_and(|id| !jobs.iter().any(|job| job.id == id)) {
        return Err(STALE.into());
    }
    if scope(&webview, &target).await? != original {
        return Err(STALE.into());
    }
    let viewer = if jobs.iter().any(|job| retryable(&job.state)) {
        ci.viewer(&cwd).await
    } else {
        None
    };
    let excerpt = if let Some(id) = selected {
        logs::fetch(&ci, &cwd, id).await
    } else {
        None
    };
    if scope(&webview, &target).await? != original {
        return Err(STALE.into());
    }
    Ok(CheckDetails {
        jobs,
        has_more,
        viewer,
        selected,
        log_unavailable: selected.is_some() && excerpt.is_none(),
        excerpt,
    })
}

fn verify_retry(
    jobs: &[Job],
    job: &Job,
    viewer: &Viewer,
    active: Option<&Viewer>,
) -> Result<(), &'static str> {
    if !retryable(&job.state) || !jobs.contains(job) || Some(viewer) != active {
        return Err(STALE);
    }
    Ok(())
}

#[tauri::command]
pub async fn repo_pr_rerun_check<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: CheckTarget,
    job: Job,
    viewer: Viewer,
) -> Result<(), String> {
    let original = scope(&webview, &target).await?;
    let _guard = CheckoutWrite::acquire(&original.0)?;
    let cwd = neutral_dir()?;
    let ci = lookup(&cwd, &original.1, &target, Filter::Open).await?;
    let doc = ci.query(&cwd, &ci.jobs_path()).await?;
    let (jobs, _) = ci.parse_jobs(&doc, &target.head_sha)?;
    let active = ci.viewer(&cwd).await;
    verify_retry(&jobs, &job, &viewer, active.as_ref())?;
    // A retry is a non-idempotent provider write. Validate the exact PR and
    // checkout again after the reads. Never replay a failed POST automatically.
    if lookup(&cwd, &original.1, &target, Filter::Open).await? != ci
        || scope(&webview, &target).await? != original
    {
        return Err(STALE.into());
    }
    let (program, host) = ci.provider();
    let path = ci.job_path(job.id, true);
    cli(
        program,
        &["api", "--hostname", host, "--method", "POST", &path],
        &cwd,
    )
    .await
    .map_err(|_| RERUN_UNKNOWN)?;
    Ok(())
}

#[cfg(test)]
mod tests;
