//! Adapted from T3 Code 3230a8a3, source-control-github/src/server/{issues.graphql,
//! GitHubIssueTracker.ts, gitHubIssueJson.ts}. MIT © 2026 T3 Tools Inc., see NOTICE.
//! Only the signed-in person can open a draft for a linked local GitHub checkout.
use super::*;
use crate::repository::write_guard::CheckoutWrite;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
#[cfg(test)]
use tests::cli_with_input;

mod forms;
#[cfg(test)]
mod tests;

const INCOMPLETE: &str = "GitHub returned incomplete issue template contents.";
const STALE: &str =
    "The checkout, window, GitHub account or templates changed. Reload the templates.";
const FAILED: &str = "Couldn’t confirm creation. Check the repository before trying again.";
const INVALID: &str = "Check the issue title, description, labels and assignees.";
const QUERY: &str = r#"query IssueTemplates($owner: String!, $name: String!) {
  viewer { id login }
  repository(owner: $owner, name: $name) {
    id nameWithOwner
    templateDirectory: object(expression: "HEAD:.github/ISSUE_TEMPLATE") {
      __typename
      ... on Tree {
        entries {
          name
          object {
            __typename
            ... on Blob { text isTruncated }
          }
        }
      }
    }
    issueTemplates {
      filename name about title body
      assignees(first: 25) { nodes { login } }
      labels(first: 50) { nodes { name } }
    }
  }
}"#;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Target {
    account: String,
    profile: String,
    window_id: String,
    space_id: Option<String>,
    folder: String,
    remote: String,
}

impl Target {
    async fn scope<R: tauri::Runtime>(
        &self,
        webview: &tauri::Webview<R>,
    ) -> Result<(PathBuf, String), String> {
        let current = || {
            crate::browser::app_windows::window_state(webview.label()).is_some_and(|state| {
                let space = state
                    .space
                    .as_deref()
                    .filter(|s| !matches!(*s, "none" | "personal"));
                !self.profile.is_empty()
                    && state.profile == self.profile
                    && !self.window_id.is_empty()
                    && state.window_id == self.window_id
                    && space == self.space_id.as_deref()
            })
        };
        if !current() {
            return Err(STALE.into());
        }
        let root = crate::project::workspace_folder(webview, &self.account, &self.folder).await?;
        let key = origin(&root, Some(&self.remote))?;
        let repo = key.strip_prefix("github.com/").ok_or(MISMATCH)?;
        if !current() {
            return Err(STALE.into());
        }
        Ok((root, repo.into()))
    }
}

#[derive(Debug, Serialize)]
pub(super) struct Template {
    key: String,
    name: String,
    about: String,
    title: String,
    body: String,
    labels: Vec<String>,
    assignees: Vec<String>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    templates: Vec<Template>,
    blank_issues_enabled: bool,
    viewer: String,
    revision: String,
}

fn text(value: &Value) -> Result<&str, &'static str> {
    value
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or(INCOMPLETE)
}

fn nodes(value: &Value, name: &str) -> Result<Vec<String>, &'static str> {
    if value.is_null() || value["nodes"].is_null() {
        return Ok(vec![]);
    }
    value["nodes"]
        .as_array()
        .ok_or(INCOMPLETE)?
        .iter()
        .filter(|node| !node.is_null())
        .map(|node| text(&node[name]).map(str::to_owned))
        .collect()
}

fn parse(raw: &str, repo: &str) -> Result<Page, &'static str> {
    let result: Value = serde_json::from_str(raw).map_err(|_| INCOMPLETE)?;
    let viewer = &result["data"]["viewer"];
    let source = &result["data"]["repository"];
    if !result["errors"].is_null() && !result["errors"].as_array().is_some_and(Vec::is_empty)
        || !text(&source["nameWithOwner"])?.eq_ignore_ascii_case(repo)
        || source.get("templateDirectory").is_none()
        || source.get("issueTemplates").is_none()
    {
        return Err(INCOMPLETE);
    }
    let mut templates = Vec::new();
    if !source["issueTemplates"].is_null() {
        for item in source["issueTemplates"].as_array().ok_or(INCOMPLETE)? {
            let Some(filename) = item["filename"].as_str().filter(|v| !v.trim().is_empty()) else {
                continue;
            };
            let optional = |k: &str| item[k].as_str().unwrap_or_default().to_owned();
            merge(
                &mut templates,
                Template {
                    key: filename.into(),
                    name: text(&item["name"])?.into(),
                    about: optional("about"),
                    title: optional("title"),
                    body: optional("body"),
                    labels: nodes(&item["labels"], "name")?,
                    assignees: nodes(&item["assignees"], "login")?,
                },
            )?;
        }
    }
    let blank_issues_enabled = forms::append(&source["templateDirectory"], &mut templates)?;
    let identity = (
        repo,
        text(&viewer["id"])?,
        text(&viewer["login"])?,
        text(&source["id"])?,
        &templates,
        blank_issues_enabled,
    );
    let bytes = serde_json::to_vec(&identity).map_err(|_| INCOMPLETE)?;
    if bytes.len() > 1024 * 1024 {
        return Err(INCOMPLETE);
    }
    Ok(Page {
        viewer: text(&viewer["login"])?.into(),
        revision: hex::encode(Sha256::digest(bytes)),
        templates,
        blank_issues_enabled,
    })
}

fn merge(list: &mut Vec<Template>, next: Template) -> Result<(), &'static str> {
    let basename = |s: &str| s.rsplit('/').next().unwrap_or_default().to_string();
    let name = basename(&next.key);
    if name.is_empty()
        || next.key.len() > 512
        || next.key.chars().any(char::is_control)
        || next.name.len() > 256
        || next.name.chars().any(char::is_control)
        || next.title.len() > 4096
        || next.body.len() > 262144
        || next.about.len() > 16384
        || next.labels.len() > 50
        || next.assignees.len() > 25
    {
        return Err(INCOMPLETE);
    }
    if let Some(item) = list.iter_mut().find(|entry| basename(&entry.key) == name) {
        *item = next;
    } else if list.len() >= 100 {
        return Err(INCOMPLETE);
    } else {
        list.push(next);
    }
    Ok(())
}

async fn read(repo: &str) -> Result<Page, &'static str> {
    let (owner, name) = repo.split_once('/').ok_or(MISMATCH)?;
    let input =
        serde_json::to_vec(&json!({"query": QUERY, "variables": {"owner": owner,"name":name}}))
            .map_err(|_| INCOMPLETE)?;
    let raw = cli_with_input(
        "gh",
        &["api", "--hostname", "github.com", "graphql", "--input", "-"],
        &neutral_dir()?,
        Some(input),
    )
    .await?;
    parse(&raw, repo)
}

#[tauri::command]
pub async fn repo_github_issue_templates<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
) -> Result<Page, String> {
    let initial = target.scope(&webview).await?;
    let page = read(&initial.1).await?;
    if target.scope(&webview).await? != initial {
        return Err(STALE.into());
    }
    Ok(page)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Draft {
    revision: String,
    template_key: Option<String>,
    title: String,
    body: String,
    labels: Vec<String>,
    assignees: Vec<String>,
}

fn valid_names(names: &[String], assignees: bool) -> bool {
    let mut unique = std::collections::HashSet::new();
    names.len() <= if assignees { 10 } else { 100 }
        && names.iter().all(|name| {
            !name.is_empty()
                && name.len() <= 256
                && name.trim() == name
                && !name.chars().any(char::is_control)
                && unique.insert(name.to_lowercase())
                && (!assignees
                    || !name.starts_with('-')
                        && name
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"-_.[]".contains(&b)))
        })
}

impl Draft {
    fn request(&self, page: &Page) -> Result<Vec<u8>, &'static str> {
        if self.revision != page.revision
            || match &self.template_key {
                Some(key) => !page.templates.iter().any(|item| item.key == *key),
                None => !page.blank_issues_enabled,
            }
        {
            return Err(STALE);
        }
        let title = self.title.trim();
        if title.is_empty()
            || title.chars().any(char::is_control)
            || title.chars().count() > 256
            || self.body.len() > 262144
            || self.body.contains('\0')
            || !valid_names(&self.labels, false)
            || !valid_names(&self.assignees, true)
        {
            return Err(INVALID);
        }
        let mut request = json!({"title": title, "body":self.body.trim()});
        if !self.labels.is_empty() {
            request["labels"] = json!(self.labels);
        }
        if !self.assignees.is_empty() {
            request["assignees"] = json!(self.assignees);
        }
        serde_json::to_vec(&request).map_err(|_| INVALID)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Created {
    metadata_applied: bool,
}

fn confirmed(raw: &str, repo: &str, draft: &Draft, viewer: &str) -> Result<Created, &'static str> {
    let item: Value = serde_json::from_str(raw).map_err(|_| FAILED)?;
    let number = item["number"].as_u64().ok_or(FAILED)?;
    let url = item["html_url"].as_str().ok_or(FAILED)?;
    verify_identity(&format!("github.com/{repo}"), Kind::Issues, number, url)
        .map_err(|_| FAILED)?;
    if !item["pull_request"].is_null() || item["user"]["login"] != viewer {
        return Err(FAILED);
    }
    let includes = |values: &[String], key: &str, field: &str| {
        values.iter().all(|v| {
            item[key].as_array().is_some_and(|rows| {
                rows.iter().any(|row| {
                    row[field]
                        .as_str()
                        .is_some_and(|name| name.eq_ignore_ascii_case(v))
                })
            })
        })
    };
    Ok(Created {
        metadata_applied: includes(&draft.labels, "labels", "name")
            && includes(&draft.assignees, "assignees", "login"),
    })
}

#[tauri::command]
pub async fn repo_github_create_issue<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
    draft: Draft,
) -> Result<Created, String> {
    let initial = target.scope(&webview).await?;
    let _guard = CheckoutWrite::acquire(&initial.0)?;
    let page = read(&initial.1).await?;
    let request = draft.request(&page)?;
    let cwd = neutral_dir()?;
    let path = format!("repos/{}/issues", initial.1);
    if target.scope(&webview).await? != initial {
        return Err(STALE.into());
    }
    // Never use ambient gh repository selection or pass issue contents in argv.
    let raw = cli_with_input(
        "gh",
        &[
            "api",
            "--hostname",
            "github.com",
            "-X",
            "POST",
            &path,
            "--input",
            "-",
        ],
        &cwd,
        Some(request),
    )
    .await
    .map_err(|_| FAILED)?;
    if target.scope(&webview).await.ok().as_ref() != Some(&initial) {
        return Err(FAILED.into());
    }
    Ok(confirmed(&raw, &initial.1, &draft, &page.viewer)?)
}
