//! Adapted from Orca's pr-reviewers.ts and merge-request-review-mutations.ts.
//! MIT, Copyright (c) 2026 Lovecast Inc. See NOTICE.
use super::*;
mod teams;
// Even tests that invoke both Tauri handlers must never run an installed CLI.
use crate::repository::write_guard::CheckoutWrite;
use std::path::PathBuf;
#[cfg(test)]
use tests::cli;

const CHANGED: &str = "The request, reviewers or signed-in account changed. Reload reviewers.";
const UNCONFIRMED: &str =
    "Could not confirm the change. Check the reviewer list before trying again.";
const PER_PAGE: usize = 50;
const MAX_PAGE: u32 = 100;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Target {
    account: String,
    folder: String,
    remote: String,
    number: u64,
    url: String,
    head_sha: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    id: u64,
    login: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reviewers {
    viewer: Option<Person>,
    requested: Vec<Person>,
    candidates: Vec<Person>,
    has_more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    teams_available: Option<bool>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Request,
    Remove,
}

struct Provider {
    gitlab: bool,
    repo: String,
    item: String,
}

#[derive(PartialEq, Debug)]
struct Snapshot {
    author: u64,
    requested: Vec<Person>,
}

fn id(raw: &Value) -> Result<u64, &'static str> {
    raw["id"]
        .as_u64()
        .filter(|n| (1..=9007199254740991).contains(n))
        .ok_or(CHANGED)
}

fn valid_page(page: u32) -> Result<(), &'static str> {
    (1..=MAX_PAGE).contains(&page).then_some(()).ok_or(CHANGED)
}

impl Provider {
    // Only called after origin() and verify_identity() pin the local checkout.
    fn new(key: &str, number: u64) -> Result<Self, &'static str> {
        let (host, path) = key.split_once('/').ok_or(MISMATCH)?;
        let (repo, noun) = match host {
            "gitlab.com" => (
                format!("projects/{}", path.replace('/', "%2F")),
                "merge_requests",
            ),
            "github.com" => (format!("repos/{path}"), "pulls"),
            _ => return Err(MISMATCH),
        };
        Ok(Self {
            gitlab: host == "gitlab.com",
            item: format!("{repo}/{noun}/{number}"),
            repo,
        })
    }

    fn client(&self) -> (&'static str, &'static str) {
        if self.gitlab {
            ("glab", "gitlab.com")
        } else {
            ("gh", "github.com")
        }
    }

    async fn read(&self, cwd: &Path, path: &str) -> Result<Value, &'static str> {
        let (program, host) = self.client();
        let raw = cli(program, &["api", "--hostname", host, path], cwd).await?;
        serde_json::from_str(&raw).map_err(|_| UNAVAILABLE)
    }

    fn person(&self, raw: &Value) -> Result<Person, &'static str> {
        let login = raw[if self.gitlab { "username" } else { "login" }]
            .as_str()
            .ok_or(CHANGED)?;
        if login.is_empty()
            || login.len() > 128
            || login.starts_with('-')
            || !login
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-._[]".contains(&c))
        {
            return Err(CHANGED);
        }
        Ok(Person {
            id: id(raw)?,
            login: login.into(),
        })
    }

    fn people(&self, value: &Value) -> Result<Vec<Person>, &'static str> {
        let rows = value.as_array().ok_or(CHANGED)?;
        let mut ids = std::collections::HashSet::new();
        let mut logins = std::collections::HashSet::new();
        rows.iter()
            .map(|row| {
                let p = self.person(row)?;
                if !ids.insert(p.id) || !logins.insert(p.login.to_ascii_lowercase()) {
                    return Err(CHANGED);
                }
                Ok(p)
            })
            .collect()
    }

    fn snapshot(&self, value: &Value, target: &Target) -> Result<Snapshot, &'static str> {
        let (number, url, head, state, author, reviewers) = if self.gitlab {
            (
                &value["iid"],
                &value["web_url"],
                value["sha"]
                    .as_str()
                    .or_else(|| value["diff_refs"]["head_sha"].as_str()),
                "opened",
                &value["author"],
                &value["reviewers"],
            )
        } else {
            (
                &value["number"],
                &value["html_url"],
                value["head"]["sha"].as_str(),
                "open",
                &value["user"],
                &value["requested_reviewers"],
            )
        };
        if number.as_u64() != Some(target.number)
            || url.as_str() != Some(target.url.as_str())
            || value["state"] != state
            || head != Some(target.head_sha.as_str())
        {
            return Err(CHANGED);
        }
        let mut requested = self.people(reviewers)?;
        if !self.gitlab {
            requested.extend(self.teams(&value["requested_teams"])?);
        }
        requested.sort_by_key(|r| (r.is_team(), r.id));
        Ok(Snapshot {
            author: id(author)?,
            requested,
        })
    }

    async fn current(&self, cwd: &Path, target: &Target) -> Result<Snapshot, &'static str> {
        self.snapshot(&self.read(cwd, &self.item).await?, target)
    }

    async fn viewer(&self, cwd: &Path) -> Result<Person, &'static str> {
        self.person(&self.read(cwd, "user").await?)
    }

    fn candidate_path(&self, page: u32) -> String {
        let path = if self.gitlab {
            "members/all"
        } else {
            "assignees"
        };
        format!("{}/{path}?per_page={PER_PAGE}&page={page}", self.repo)
    }

    async fn candidates(&self, cwd: &Path, page: u32) -> Result<Vec<Person>, &'static str> {
        let members = self.read(cwd, &self.candidate_path(page)).await?;
        self.people(&members)
    }

    fn change(
        &self,
        action: Action,
        person: &Person,
        expected: &[Person],
        viewer: &Person,
        list: &Reviewers,
    ) -> Result<(&'static str, String, String), &'static str> {
        if list.viewer.as_ref() != Some(viewer) || list.requested != expected {
            return Err(CHANGED);
        }
        match action {
            Action::Request if !list.candidates.contains(person) => return Err(CHANGED),
            Action::Remove if !list.requested.contains(person) => return Err(CHANGED),
            _ => (),
        }
        if self.gitlab {
            // The GitLab endpoint replaces the complete reviewer set. Keep
            // all unrelated IDs, including users absent from this picker page.
            let mut ids: Vec<_> = list
                .requested
                .iter()
                .filter(|p| p.id != person.id)
                .map(|p| p.id.to_string())
                .collect();
            if matches!(action, Action::Request) {
                ids.push(person.id.to_string());
            }
            Ok((
                "PUT",
                self.item.clone(),
                format!("reviewer_ids={}", ids.join(",")),
            ))
        } else {
            let method = match action {
                Action::Request => "POST",
                Action::Remove => "DELETE",
            };
            Ok((
                method,
                format!("{}/requested_reviewers", self.item),
                if person.is_team() {
                    self.team_field(person)?
                } else {
                    format!("reviewers[]={}", person.login)
                },
            ))
        }
    }
}

impl Snapshot {
    fn list(self, viewer: Option<Person>, mut candidates: Vec<Person>, page: u32) -> Reviewers {
        let has_more = page < MAX_PAGE && candidates.len() >= PER_PAGE;
        candidates.retain(|p| {
            (p.is_team() || p.id != self.author)
                && !self.requested.iter().any(|r| r.same_reviewer(p))
        });
        Reviewers {
            viewer,
            requested: self.requested,
            candidates,
            has_more,
            teams_available: None,
        }
    }
}

async fn scope<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    target: &Target,
    page: u32,
) -> Result<(PathBuf, String), String> {
    valid_page(page)?;
    if target.head_sha.len() != 40 || !target.head_sha.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(CHANGED.into());
    }
    let path = crate::project::workspace_folder(webview, &target.account, &target.folder).await?;
    let key = origin(&path, Some(&target.remote))?;
    verify_identity(&key, Kind::Prs, target.number, &target.url)?;
    Ok((path, key))
}

#[tauri::command]
pub async fn repo_pr_reviewers<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
    page: u32,
) -> Result<Reviewers, String> {
    let original = scope(&webview, &target, page).await?;
    let api = Provider::new(&original.1, target.number)?;
    let cwd = neutral_dir()?;
    let (item, viewer, candidates, teams) = tokio::join!(
        api.current(&cwd, &target),
        api.viewer(&cwd),
        api.candidates(&cwd, page),
        api.team_page(&cwd, page)
    );
    if scope(&webview, &target, page).await? != original {
        return Err(CHANGED.into());
    }
    let mut list = item?.list(viewer.ok(), candidates?, page);
    // A token may list individual assignees but lack team access.
    if !api.gitlab {
        list.add_teams(page, teams);
    }
    Ok(list)
}

#[tauri::command]
pub async fn repo_pr_change_reviewer<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
    page: u32,
    viewer: Person,
    expected: Vec<Person>,
    person: Person,
    action: Action,
) -> Result<(), String> {
    let original = scope(&webview, &target, page).await?;
    let _guard = CheckoutWrite::acquire(&original.0)?;
    let api = Provider::new(&original.1, target.number)?;
    let cwd = neutral_dir()?;
    let candidates = match action {
        Action::Request if person.is_team() => api.team_page(&cwd, page).await?,
        Action::Request => api.candidates(&cwd, page).await?,
        Action::Remove if page == 1 => vec![],
        Action::Remove => return Err(CHANGED.into()),
    };
    // Do not derive a replacement list from cached rows or a search page.
    // Fetch the complete open request and viewer just before the one write.
    let (item, active) = tokio::try_join!(api.current(&cwd, &target), api.viewer(&cwd))?;
    let list = item.list(Some(active), candidates, page);
    let (method, path, field) = api.change(action, &person, &expected, &viewer, &list)?;
    if scope(&webview, &target, page).await? != original {
        return Err(CHANGED.into());
    }
    let (program, host) = api.client();
    cli(
        program,
        &["api", "--hostname", host, "-X", method, &path, "-f", &field],
        &cwd,
    )
    .await
    .map_err(|_| UNCONFIRMED)?;
    Ok(())
}

#[cfg(test)]
mod tests;
