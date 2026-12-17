//! Adapted from Orca github/issues/issue-update and github-issue-mutation-handlers
//! (MIT © 2026 Lovecast Inc.). Single-item deltas, never a replacement list.
pub(crate) mod details;
pub(crate) mod reactions;
pub(crate) mod gitlab;
use super::*;
use crate::repository::write_guard::CheckoutWrite;
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use std::path::PathBuf;
#[cfg(test)]
use tests::cli;

const CHANGED: &str = "The item, account or selected field changed. Reload the item.";
const UNCONFIRMED: &str = "Could not confirm this change. Reload the item before trying again.";
const LIMIT: usize = 50;
const LAST: u32 = 100;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Target {
    account: String,
    folder: String,
    remote: String,
    number: u64,
    url: String,
    head_sha: Option<String>,
}
impl Target {
    fn is_gitlab(&self) -> bool {
        target(&self.remote).is_ok_and(|key| key.starts_with("gitlab.com/"))
    }

    fn validate(&self, key: &str) -> Result<(), &'static str> {
        if !key.starts_with("github.com/") {
            return Err(MISMATCH);
        }
        let kind = match &self.head_sha {
            Some(head) if head.len() == 40 && head.bytes().all(|b| b.is_ascii_hexdigit()) => {
                Kind::Prs
            }
            Some(_) => return Err(CHANGED),
            None => Kind::Issues,
        };
        verify_identity(key, kind, self.number, &self.url)
    }
    fn item(&self, repo: &str) -> String {
        format!(
            "{repo}/{}/{}",
            if self.head_sha.is_some() {
                "pulls"
            } else {
                "issues"
            },
            self.number
        )
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Field {
    Labels,
    Assignees,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Add,
    Remove,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: u64,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choices {
    viewer: Entry,
    revision: String,
    selected: Vec<Entry>,
    candidates: Vec<Entry>,
    has_more: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Change {
    field: Field,
    page: u32,
    viewer: Entry,
    revision: String,
    expected: Vec<Entry>,
    value: Entry,
    action: Action,
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Self::Labels => "labels",
            Self::Assignees => "assignees",
        }
    }
    fn entry(self, row: &Value) -> Result<Entry, &'static str> {
        let id = row["id"]
            .as_u64()
            .filter(|n| (1..=9007199254740991).contains(n))
            .ok_or(CHANGED)?;
        let name = row[match self {
            Self::Labels => "name",
            Self::Assignees => "login",
        }]
        .as_str()
        .ok_or(CHANGED)?;
        if name.is_empty()
            || name.len() > 256
            || name.trim() != name
            || name.chars().any(char::is_control)
            || matches!(name, "." | "..")
            || (matches!(self, Self::Assignees)
                && (name.starts_with('-')
                    || !name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.[]".contains(&b))))
        {
            return Err(CHANGED);
        }
        Ok(Entry {
            id,
            name: name.to_owned(),
        })
    }
    fn entries(self, rows: &Value) -> Result<Vec<Entry>, &'static str> {
        let mut ids = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        rows.as_array()
            .ok_or(CHANGED)?
            .iter()
            .map(|raw| {
                let row = self.entry(raw)?;
                if !ids.insert(row.id) || !names.insert(row.name.to_lowercase()) {
                    return Err(CHANGED);
                }
                Ok(row)
            })
            .collect()
    }
    fn state(self, target: &Target, item: &Value) -> Result<(String, Vec<Entry>), &'static str> {
        if item["number"].as_u64() != Some(target.number)
            || item["html_url"].as_str() != Some(target.url.as_str())
            || item["state"] != "open"
            || (target.head_sha.is_none() && !item["pull_request"].is_null())
            || item["head"]["sha"].as_str() != target.head_sha.as_deref()
        {
            return Err(CHANGED);
        }
        let revision = item["updated_at"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 64)
            .ok_or(CHANGED)?;
        let mut selected = self.entries(&item[self.name()])?;
        selected.sort_by_key(|v| v.id);
        Ok((revision.into(), selected))
    }
}

async fn read(path: &str) -> Result<Value, &'static str> {
    let raw = cli(
        "gh",
        &["api", "--hostname", "github.com", path],
        &neutral_dir()?,
    )
    .await?;
    serde_json::from_str(&raw).map_err(|_| UNAVAILABLE)
}

async fn candidates(repo: &str, field: Field, page: u32) -> Result<Vec<Entry>, &'static str> {
    let path = format!("{repo}/{}?per_page={LIMIT}&page={page}", field.name());
    let list = field.entries(&read(&path).await?)?;
    if list.len() > LIMIT {
        return Err(CHANGED);
    }
    Ok(list)
}

async fn scope<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    target: &Target,
    page: u32,
) -> Result<(PathBuf, String), String> {
    if !(1..=LAST).contains(&page) {
        return Err(CHANGED.into());
    }
    let root = crate::project::workspace_folder(webview, &target.account, &target.folder).await?;
    let key = origin(&root, Some(&target.remote))?;
    target.validate(&key)?;
    Ok((
        root,
        format!("repos/{}", key.strip_prefix("github.com/").ok_or(MISMATCH)?),
    ))
}

#[tauri::command]
pub async fn repo_tracker_fields<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
    field: Field,
    page: u32,
) -> Result<Choices, String> {
    if target.is_gitlab() {
        return gitlab::list(&webview, &target, field, page).await;
    }
    let original = scope(&webview, &target, page).await?;
    let endpoint = target.item(&original.1);
    let (item, who, candidates) = tokio::try_join!(
        read(&endpoint),
        read("user"),
        candidates(&original.1, field, page)
    )?;
    let (revision, selected) = field.state(&target, &item)?;
    if scope(&webview, &target, page).await? != original {
        return Err(CHANGED.into());
    }
    Ok(Choices {
        viewer: Field::Assignees.entry(&who)?,
        revision,
        selected,
        has_more: candidates.len() == LIMIT && page < LAST,
        candidates,
    })
}

impl Change {
    fn request(
        &self,
        repo: &str,
        target: &Target,
        item: &Value,
        viewer: &Value,
        available: &[Entry],
    ) -> Result<Vec<String>, &'static str> {
        let (revision, selected) = self.field.state(target, item)?;
        if self.viewer != Field::Assignees.entry(viewer)?
            || self.revision != revision
            || self.expected != selected
        {
            return Err(CHANGED);
        }
        match self.action {
            Action::Add
                if !available.contains(&self.value)
                    || selected.iter().any(|e| {
                        e.id == self.value.id || e.name.eq_ignore_ascii_case(&self.value.name)
                    }) =>
            {
                return Err(CHANGED)
            }
            Action::Remove if self.page != 1 || !selected.contains(&self.value) => {
                return Err(CHANGED)
            }
            _ => (),
        }
        // GitHub exposes both PR and issue labels/assignees through its issue
        // endpoints. Use raw single-value fields. Commas in labels are literal.
        let path = format!("{repo}/issues/{}/{}", target.number, self.field.name());
        let method = if matches!(self.action, Action::Add) {
            "POST"
        } else {
            "DELETE"
        };
        let mut args = vec![
            "api".into(),
            "--hostname".into(),
            "github.com".into(),
            "-X".into(),
            method.into(),
        ];
        if matches!((self.field, self.action), (Field::Labels, Action::Remove)) {
            let encoded = utf8_percent_encode(&self.value.name, NON_ALPHANUMERIC);
            args.push(format!("{path}/{encoded}"));
        } else {
            args.extend([
                path,
                "-f".into(),
                format!("{}[]={}", self.field.name(), self.value.name),
            ]);
        }
        Ok(args)
    }
    fn confirmed(&self, target: &Target, result: &Value) -> bool {
        let rows = match self.field {
            Field::Labels => result,
            Field::Assignees
                if result["number"].as_u64() == Some(target.number)
                    && result["html_url"].as_str() == Some(target.url.as_str()) =>
            {
                &result["assignees"]
            }
            _ => return false,
        };
        self.field
            .entries(rows)
            .is_ok_and(|entries| match self.action {
                Action::Add => entries.contains(&self.value),
                Action::Remove => entries.iter().all(|e| {
                    e.id != self.value.id && !e.name.eq_ignore_ascii_case(&self.value.name)
                }),
            })
    }
}

#[tauri::command]
pub async fn repo_tracker_change_field<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
    change: Change,
) -> Result<(), String> {
    if target.is_gitlab() {
        return gitlab::change(&webview, &target, change).await;
    }
    let original = scope(&webview, &target, change.page).await?;
    let _guard = CheckoutWrite::acquire(&original.0)?;
    let available = match change.action {
        Action::Add => candidates(&original.1, change.field, change.page).await?,
        Action::Remove => Vec::new(),
    };
    let endpoint = target.item(&original.1);
    let (item, viewer) = tokio::try_join!(read(&endpoint), read("user"))?;
    let args = change.request(&original.1, &target, &item, &viewer, &available)?;
    let cwd = neutral_dir()?;
    if scope(&webview, &target, change.page).await? != original {
        return Err(CHANGED.into());
    }
    let raw = cli(
        "gh",
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
        &cwd,
    )
    .await
    .map_err(|_| UNCONFIRMED)?;
    let result: Value = serde_json::from_str(&raw).map_err(|_| UNCONFIRMED)?;
    if !change.confirmed(&target, &result) {
        return Err(UNCONFIRMED.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
