//! GitLab.com metadata. Adapted from Orca gitlab/issues/issue-update,
//! projects/project-label-and-member-lookup and merge-requests/merge-request-update.
//! MIT © 2026 Lovecast Inc. See NOTICE.
pub(crate) mod discussions;
use super::*;
use serde_json::json;
#[cfg(test)]
use tests::glab;
#[cfg(not(test))]
async fn glab(args: &[&str], input: Option<Vec<u8>>) -> Result<String, &'static str> {
    cli_with_input("glab", args, &neutral_dir()?, input).await
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Project {
    pub(super) root: PathBuf,
    slug: String,
    path: String,
    item: String,
}

pub(super) async fn scope<R: tauri::Runtime>(
    view: &tauri::Webview<R>,
    t: &Target,
    page: u32,
) -> Result<Project, String> {
    if !(1..=LAST).contains(&page) {
        return Err(CHANGED.into());
    }
    let root = crate::project::workspace_folder(view, &t.account, &t.folder).await?;
    let key = origin(&root, Some(&t.remote))?;
    let (kind, noun) = match &t.head_sha {
        Some(sha) if sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()) => {
            (Kind::Prs, "merge_requests")
        }
        Some(_) => return Err(CHANGED.into()),
        None => (Kind::Issues, "issues"),
    };
    let slug = key.strip_prefix("gitlab.com/").ok_or(MISMATCH)?;
    verify_identity(&key, kind, t.number, &t.url)?;
    let path = format!("projects/{}", slug.replace('/', "%2F"));
    let item = format!("{path}/{noun}/{}", t.number);
    Ok(Project {
        root,
        path,
        item,
        slug: slug.to_owned(),
    })
}

async fn read(path: &str) -> Result<Value, &'static str> {
    let raw = glab(&["api", "--hostname", "gitlab.com", path], None).await?;
    serde_json::from_str(&raw).map_err(|_| UNAVAILABLE)
}

pub(super) async fn put(project: &Project, changes: Value) -> Result<Value, &'static str> {
    let input = serde_json::to_vec(&changes).map_err(|_| CHANGED)?;
    let raw = glab(
        &[
            "api",
            "--hostname",
            "gitlab.com",
            "-X",
            "PUT",
            &project.item,
            "-H",
            "Content-Type: application/json",
            "--input",
            "-",
        ],
        Some(input),
    )
    .await
    .map_err(|_| UNCONFIRMED)?;
    serde_json::from_str(&raw).map_err(|_| UNCONFIRMED)
}

// Only the response field names differ. Validate the native identifier,
// canonical URL, item kind and the exact MR head independently of the UI.
pub(super) fn checked(t: &Target, value: &Value) -> Result<Value, &'static str> {
    let sha = value["sha"]
        .as_str()
        .or_else(|| value["diff_refs"]["head_sha"].as_str());
    let state = match value["state"].as_str() {
        Some("opened") => "open",
        Some("closed") if t.head_sha.is_none() => "closed",
        _ => return Err(CHANGED),
    };
    if value["iid"].as_u64() != Some(t.number)
        || value["web_url"].as_str() != Some(t.url.as_str())
        || sha != t.head_sha.as_deref()
        || value["id"].as_u64().is_none_or(|id| id == 0)
        || value["updated_at"].as_str().is_none_or(str::is_empty)
    {
        return Err(CHANGED);
    }
    let mut item = value.clone();
    item["number"] = value["iid"].clone();
    item["html_url"] = value["web_url"].clone();
    item["head"] = json!({"sha":sha});
    item["state"] = json!(state);
    item["body"] = value.get("description").cloned().ok_or(CHANGED)?;
    Ok(item)
}

pub(super) async fn current(project: &Project, t: &Target) -> Result<(Value, Value), &'static str> {
    let (raw, viewer) = tokio::try_join!(read(&project.item), read("user"))?;
    let who = json!({"id":viewer["id"],"login":viewer["username"]});
    Field::Assignees.entry(&who)?;
    Ok((checked(t, &raw)?, who))
}

fn entries(field: Field, raw: &Value, options: bool) -> Result<Vec<Entry>, &'static str> {
    let mut rows = Vec::new();
    for v in raw.as_array().ok_or(CHANGED)? {
        match field {
            Field::Labels => {
                // GitLab item labels are names, whereas project label options
                // carry numeric IDs. Generate a stable display key in both
                // lists and always recheck the full name before submitting.
                let name = if options {
                    field.entry(v)?.name
                } else {
                    v.as_str().ok_or(CHANGED)?.to_string()
                };
                if name.contains(',') {
                    return Err(CHANGED);
                }
                let digest = blake3::hash(name.as_bytes());
                let id =
                    u64::from_le_bytes(digest.as_bytes()[..8].try_into().map_err(|_| CHANGED)?)
                        % 9_007_199_254_740_991
                        + 1;
                rows.push(json!({"id":id,"name":name}));
            }
            Field::Assignees => rows.push(json!({"id":v["id"],"login":v["username"]})),
        }
    }
    field.entries(&Value::Array(rows))
}

async fn candidates(
    project: &Project,
    field: Field,
    page: u32,
) -> Result<Vec<Entry>, &'static str> {
    let suffix = match field {
        Field::Labels => "labels",
        Field::Assignees => "members/all",
    };
    let endpoint = format!("{}/{suffix}?per_page={LIMIT}&page={page}", project.path);
    let choices = entries(field, &read(&endpoint).await?, true)?;
    if choices.len() > LIMIT {
        return Err(CHANGED);
    }
    Ok(choices)
}

fn selected(item: &Value, field: Field) -> Result<Vec<Entry>, &'static str> {
    if item["state"] != "open" {
        return Err(CHANGED);
    }
    let mut rows = entries(field, &item[field.name()], false)?;
    rows.sort_by_key(|v| v.id);
    Ok(rows)
}
fn allowed(t: &Target, field: Field) -> bool {
    t.head_sha.is_none() || matches!(field, Field::Labels)
}

pub(super) async fn list<R: tauri::Runtime>(
    view: &tauri::Webview<R>,
    t: &Target,
    field: Field,
    page: u32,
) -> Result<Choices, String> {
    if !allowed(t, field) {
        return Err(CHANGED.into());
    }
    let project = scope(view, t, page).await?;
    let ((item, viewer), options) =
        tokio::try_join!(current(&project, t), candidates(&project, field, page))?;
    if scope(view, t, page).await? != project {
        return Err(CHANGED.into());
    }
    Ok(Choices {
        viewer: Field::Assignees.entry(&viewer)?,
        revision: item["updated_at"].as_str().ok_or(CHANGED)?.into(),
        selected: selected(&item, field)?,
        has_more: options.len() == LIMIT && page < LAST,
        candidates: options,
    })
}

fn delta(c: &Change, item: &Value, viewer: &Value, options: &[Entry]) -> Result<(), &'static str> {
    let previous = selected(item, c.field)?;
    if c.expected != previous
        || c.viewer != Field::Assignees.entry(viewer)?
        || Some(c.revision.as_str()) != item["updated_at"].as_str()
    {
        return Err(CHANGED);
    }
    match c.action {
        Action::Add
            if !options.contains(&c.value)
                || previous
                    .iter()
                    .any(|v| v.id == c.value.id || v.name.eq_ignore_ascii_case(&c.value.name)) =>
        {
            Err(CHANGED)
        }
        Action::Remove if c.page != 1 || !previous.contains(&c.value) => Err(CHANGED),
        _ => Ok(()),
    }
}

fn supported_version(raw: &str) -> bool {
    // Orca relies on +/- username semantics introduced in glab 1.22.
    let mut parts = raw
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .trim_start_matches('v')
        .split('.');
    let version = parts
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .zip(parts.next().and_then(|s| s.parse::<u32>().ok()));
    version.is_some_and(|v| v >= (1, 22))
}

pub(super) async fn change<R: tauri::Runtime>(
    view: &tauri::Webview<R>,
    t: &Target,
    c: Change,
) -> Result<(), String> {
    if !allowed(t, c.field) {
        return Err(CHANGED.into());
    }
    let project = scope(view, t, c.page).await?;
    let _guard = CheckoutWrite::acquire(&project.root)?;
    if matches!(c.field, Field::Assignees) && !supported_version(&glab(&["--version"], None).await?)
    {
        return Err(UNAVAILABLE.into());
    }
    let choices = match c.action {
        Action::Add => candidates(&project, c.field, c.page).await?,
        Action::Remove => Vec::new(),
    };
    let (item, viewer) = current(&project, t).await?;
    delta(&c, &item, &viewer, &choices)?;
    if scope(view, t, c.page).await? != project {
        return Err(CHANGED.into());
    }
    let add = matches!(c.action, Action::Add);
    let result = match c.field {
        Field::Labels => {
            let key = if add { "add_labels" } else { "remove_labels" };
            let raw = put(&project, json!({(key):c.value.name})).await?;
            checked(t, &raw).map_err(|_| UNCONFIRMED)?
        }
        Field::Assignees => {
            let flag = format!("--assignee={}{}", if add { "+" } else { "-" }, c.value.name);
            let address = format!("https://gitlab.com/{}", project.slug);
            glab(
                &[
                    "issue",
                    "update",
                    &t.number.to_string(),
                    "-R",
                    &address,
                    &flag,
                ],
                None,
            )
            .await
            .map_err(|_| UNCONFIRMED)?;
            if scope(view, t, c.page).await? != project {
                return Err(UNCONFIRMED.into());
            }
            let reloaded = read(&project.item).await.map_err(|_| UNCONFIRMED)?;
            checked(t, &reloaded).map_err(|_| UNCONFIRMED)?
        }
    };
    let next = selected(&result, c.field).map_err(|_| UNCONFIRMED)?;
    if next.contains(&c.value) != add
        || c.expected
            .iter()
            .any(|old| old != &c.value && !next.contains(old))
    {
        return Err(UNCONFIRMED.into());
    }
    Ok(())
}
#[cfg(test)]
mod tests;
