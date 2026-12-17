//! Orca github/project-view and GUI project table, MIT © 2026 Lovecast Inc.
//! Explicit project link or person-requested discovery. No shared Space writes.
use super::*;
use serde_json::json;
use sha2::{Digest, Sha256};
pub(crate) mod changes;
pub(crate) mod discovery;
mod normalize;
#[cfg(test)]
mod tests;
mod wire;
use normalize::*;

const INVALID: &str = "Use a GitHub project URL like https://github.com/orgs/example/projects/1.";
const CHANGED: &str = "The GitHub project, viewer or item changed. Refresh before continuing.";
const UNKNOWN: &str = "GitHub didn’t confirm the change. Refresh before trying again.";
type Checked<T> = Result<T, String>;

struct Reference {
    owner: String,
    root: &'static str,
    url: String,
    number: i32,
    view: Option<i32>,
}

fn positive(s: &str) -> Checked<i32> {
    s.parse::<i32>()
        .ok()
        .filter(|n| *n > 0 && n.to_string() == s)
        .ok_or_else(|| INVALID.into())
}

impl Reference {
    fn parse(input: &str) -> Checked<Self> {
        let link = input.trim();
        if link.len() > 512 {
            return Err(INVALID.into());
        }
        let parts = link
            .strip_prefix("https://github.com/")
            .ok_or(INVALID)?
            .trim_end_matches('/')
            .split('/')
            .collect::<Vec<_>>();
        let (kind, owner, num, view) = match parts.as_slice() {
            [kind, owner, "projects", num] => (*kind, *owner, *num, None),
            [kind, owner, "projects", num, "views", v] => (*kind, *owner, *num, Some(positive(v)?)),
            _ => return Err(INVALID.into()),
        };
        let root = match kind {
            "orgs" => "organization",
            "users" => "user",
            _ => return Err(INVALID.into()),
        };
        if owner.is_empty()
            || owner.len() > 39
            || owner.starts_with('-')
            || owner.ends_with('-')
            || owner.contains("--")
            || !owner
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            return Err(INVALID.into());
        }
        let number = positive(num)?;
        Ok(Self {
            owner: owner.into(),
            root,
            number,
            url: format!("https://github.com/{kind}/{owner}/projects/{number}"),
            view,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    account: String,
    remote: String,
    url: String,
    cursor: Option<String>,
    expected: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    title: String,
    url: String,
    viewer: String,
    fields: Vec<Field>,
    views: Vec<View>,
    view: Option<i32>,
    rows: Vec<ItemRow>,
    next: Option<String>,
    revision: String,
    limited: bool,
}

fn digest(value: &Value) -> String {
    format!("{:x}", Sha256::digest(value.to_string().as_bytes()))
}

fn verify<R: tauri::Runtime>(webview: &tauri::Webview<R>, account: &str) -> Checked<()> {
    crate::project::person_window(webview)?;
    if account.is_empty()
        || crate::agents::run_control::windows::account_of_window(webview.label()).as_deref()
            != Some(account)
    {
        return Err(CHANGED.into());
    }
    Ok(())
}

impl Request {
    async fn read(&self, check: impl Fn() -> Checked<()>) -> Checked<(String, Page)> {
        let repo = target(&self.remote)?;
        let slug = repo.strip_prefix("github.com/").ok_or(INVALID)?;
        let reference = Reference::parse(&self.url)?;
        if self
            .cursor
            .as_ref()
            .is_some_and(|s| !valid_token(s) || self.expected.is_none())
        {
            return Err(CHANGED.into());
        }
        check()?;
        let config = reference.config().await?;
        check()?;
        let mut page = Page::parse(&reference, &config, &repo)?;
        if self
            .expected
            .as_ref()
            .is_some_and(|revision| revision != &page.revision)
        {
            return Err(CHANGED.into());
        }
        let query = page
            .views
            .iter()
            .find(|v| Some(v.number) == page.view)
            .map_or("", |v| v.filter.as_str());
        let data = reference
            .page(&format!("repo:{slug} {query}"), self.cursor.as_deref())
            .await?;
        check()?;
        let project = &config["owner"]["projectV2"];
        if data["viewer"] != config["viewer"]
            || data["owner"]["projectV2"]["id"] != project["id"]
            || data["owner"]["projectV2"]["url"] != project["url"]
        {
            return Err(CHANGED.into());
        }
        page.fill(&repo, &data["owner"]["projectV2"]["items"])?;
        if page.next.is_some() && page.next == self.cursor {
            return Err(CHANGED.into());
        }
        Ok((token(&project["id"])?, page))
    }
}

#[tauri::command]
pub async fn repo_github_project<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    request: Request,
) -> Checked<Page> {
    Ok(request.read(|| verify(&webview, &request.account)).await?.1)
}
