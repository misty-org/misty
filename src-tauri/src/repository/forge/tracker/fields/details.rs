//! Adapted from Orca github/issues/issue-update.ts and task-page-github-status-actions.
//! MIT, Copyright (c) 2026 Lovecast Inc. See NOTICE.
use super::*;
#[cfg(test)]
use tests::run;
mod gitlab_text;

#[derive(Serialize, Debug)]
pub struct Details {
    number: u64,
    title: String,
    body: String,
    state: String,
    revision: String,
    viewer: Entry,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Completed,
    NotPlanned,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum Operation {
    Edit {
        title: Option<String>,
        body: Option<String>,
    },
    Close {
        reason: Reason,
    },
    CloseIssue,
    Reopen,
    Duplicate {
        number: u64,
        revision: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    viewer: Entry,
    revision: String,
    operation: Operation,
}

struct Request {
    args: Vec<String>,
    // Serialized provider fields only. Never interpret a leading '@', '-'
    // or a brace in someone's text as an option, filename or template.
    stdin: Option<Vec<u8>>,
}

#[cfg(not(test))]
async fn run(request: Request) -> Result<String, &'static str> {
    let args: Vec<_> = request.args.iter().map(String::as_str).collect();
    cli_with_input("gh", &args, &neutral_dir()?, request.stdin).await
}

async fn fetch(endpoint: String) -> Result<Value, &'static str> {
    let raw = run(Request {
        args: vec![
            "api".into(),
            "--hostname".into(),
            "github.com".into(),
            endpoint,
        ],
        stdin: None,
    })
    .await?;
    serde_json::from_str(&raw).map_err(|_| UNAVAILABLE)
}

fn duplicate_target(target: &Target, number: u64) -> Result<Target, &'static str> {
    if target.head_sha.is_some()
        || target.number == number
        || !(1..=9007199254740991).contains(&number)
    {
        return Err(CHANGED);
    }
    let (prefix, _) = target.url.rsplit_once('/').ok_or(CHANGED)?;
    Ok(Target {
        account: target.account.clone(),
        folder: target.folder.clone(),
        remote: target.remote.clone(),
        number,
        url: format!("{prefix}/{number}"),
        head_sha: None,
    })
}

fn parse(target: &Target, value: &Value, viewer: &Value) -> Result<Details, &'static str> {
    let state = value["state"].as_str().ok_or(CHANGED)?;
    let title = value["title"].as_str().ok_or(CHANGED)?;
    let body = match value.get("body") {
        Some(Value::Null) => "",
        Some(Value::String(s)) => s.as_str(),
        _ => return Err(CHANGED),
    };
    if value["number"].as_u64() != Some(target.number)
        || value["html_url"].as_str() != Some(target.url.as_str())
        || !matches!(state, "open" | "closed")
        || (target.head_sha.is_some() && state != "open")
        || (target.head_sha.is_none() && !value["pull_request"].is_null())
        || value["head"]["sha"].as_str() != target.head_sha.as_deref()
        || title.is_empty()
        || title.len() > 4096
        || body.len() > 512 * 1024
    {
        return Err(CHANGED);
    }
    let id = value["id"].as_u64().filter(|id| *id > 0).ok_or(CHANGED)?;
    let updated = value["updated_at"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(CHANGED)?;
    let raw = serde_json::to_vec(&(
        id,
        &target.url,
        &target.head_sha,
        state,
        &value["state_reason"],
        updated,
        title,
        body,
    ))
    .map_err(|_| CHANGED)?;
    Ok(Details {
        number: target.number,
        title: title.to_owned(),
        body: body.into(),
        state: state.into(),
        revision: blake3::hash(&raw).to_hex().to_string(),
        viewer: Field::Assignees.entry(viewer)?,
    })
}

fn edit_payload(
    old: &Details,
    title: &Option<String>,
    body: &Option<String>,
    field: &str,
) -> Result<serde_json::Map<String, Value>, &'static str> {
    let mut payload = serde_json::Map::new();
    if let Some(text) = title {
        if text.trim().is_empty()
            || text.trim() != text
            || text.chars().count() > 256
            || text.chars().any(char::is_control)
            || text == &old.title
        {
            return Err(CHANGED);
        }
        payload.insert("title".into(), Value::String(text.clone()));
    }
    if let Some(text) = body {
        if text.contains('\0') || text.chars().count() > 65_536 || text == &old.body {
            return Err(CHANGED);
        }
        payload.insert(field.into(), Value::String(text.clone()));
    }
    if payload.is_empty() {
        return Err(CHANGED);
    }

    Ok(payload)
}
impl Operation {
    fn request(
        &self,
        target: &Target,
        repo: &str,
        old: &Details,
        other: Option<&Details>,
    ) -> Result<Request, &'static str> {
        if let Operation::Edit { title, body } = self {
            let payload = edit_payload(old, title, body, "body")?;
            return Ok(Request {
                args: vec![
                    "api".into(),
                    "--hostname".into(),
                    "github.com".into(),
                    "-X".into(),
                    "PATCH".into(),
                    target.item(repo),
                    "--input".into(),
                    "-".into(),
                ],
                stdin: Some(serde_json::to_vec(&payload).map_err(|_| CHANGED)?),
            });
        }
        if target.head_sha.is_some() {
            return Err(CHANGED);
        }
        let project = repo.strip_prefix("repos/").ok_or(CHANGED)?;
        let reopen = matches!(self, Self::Reopen);
        if reopen != (old.state == "closed") {
            return Err(CHANGED);
        }
        let action = if reopen { "reopen" } else { "close" };
        let mut args = vec![
            "issue".into(),
            action.into(),
            target.number.to_string(),
            "--repo".into(),
            format!("github.com/{project}"),
        ];
        match self {
            Self::Close { reason } => {
                let name = match reason {
                    Reason::Completed => "completed",
                    Reason::NotPlanned => "not planned",
                };
                args.extend(["--reason".into(), name.into()]);
            }
            Self::Duplicate { number, revision } => {
                duplicate_target(target, *number)?;
                let other = other.ok_or(CHANGED)?;
                if other.number != *number
                    || &other.revision != revision
                    || old.viewer != other.viewer
                {
                    return Err(CHANGED);
                }
                args.extend(["--duplicate-of".into(), number.to_string()]);
            }
            Self::Reopen => (),
            _ => return Err(CHANGED),
        }
        Ok(Request { args, stdin: None })
    }

    fn confirmed(&self, next: &Details, value: &Value) -> bool {
        match self {
            Self::Edit { title, body } => {
                title.as_ref().is_none_or(|s| s == &next.title)
                    && body.as_ref().is_none_or(|s| s == &next.body)
            }
            Self::Close { reason } => {
                next.state == "closed"
                    && value["state_reason"]
                        == match reason {
                            Reason::Completed => "completed",
                            Reason::NotPlanned => "not_planned",
                        }
            }
            Self::CloseIssue => false,
            Self::Reopen => next.state == "open",
            Self::Duplicate { .. } => {
                next.state == "closed" && value["state_reason"] == "duplicate"
            }
        }
    }
}

#[tauri::command]
pub async fn repo_tracker_details<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
    duplicate: Option<u64>,
) -> Result<Details, String> {
    if target.is_gitlab() {
        if duplicate.is_some() {
            return Err(CHANGED.into());
        }
        return gitlab_text::details(&webview, &target).await;
    }
    let original = scope(&webview, &target, 1).await?;
    let candidate = duplicate
        .map(|n| duplicate_target(&target, n))
        .transpose()?;
    let item = candidate.as_ref().unwrap_or(&target);
    let (value, viewer) = tokio::try_join!(fetch(item.item(&original.1)), fetch("user".into()))?;
    let current = parse(item, &value, &viewer)?;
    if scope(&webview, &target, 1).await? != original {
        return Err(CHANGED.into());
    }
    Ok(current)
}

#[tauri::command]
pub async fn repo_tracker_update_details<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
    update: Update,
) -> Result<(), String> {
    if target.is_gitlab() {
        return gitlab_text::update(&webview, &target, update).await;
    }
    let original = scope(&webview, &target, 1).await?;
    let _guard = CheckoutWrite::acquire(&original.0)?;
    let other = if let Operation::Duplicate { number, .. } = &update.operation {
        let t = duplicate_target(&target, *number)?;
        let raw = fetch(t.item(&original.1)).await?;
        Some((t, raw))
    } else {
        None
    };
    let (item, viewer) = tokio::try_join!(fetch(target.item(&original.1)), fetch("user".into()))?;
    let fresh = parse(&target, &item, &viewer)?;
    if update.viewer != fresh.viewer || update.revision != fresh.revision {
        return Err(CHANGED.into());
    }
    let candidate = other.map(|(t, v)| parse(&t, &v, &viewer)).transpose()?;
    let request = update
        .operation
        .request(&target, &original.1, &fresh, candidate.as_ref())?;
    if scope(&webview, &target, 1).await? != original {
        return Err(CHANGED.into());
    }
    let response = run(request).await.map_err(|_| UNCONFIRMED)?;
    // Read back gh issue close/reopen because these commands are idempotent
    // on stale state. A lost acknowledgement never retries the write.
    if scope(&webview, &target, 1).await? != original {
        return Err(UNCONFIRMED.into());
    }
    let result: Value = match update.operation {
        Operation::Edit { .. } => serde_json::from_str(&response).map_err(|_| UNCONFIRMED)?,
        _ => fetch(target.item(&original.1))
            .await
            .map_err(|_| UNCONFIRMED)?,
    };
    let observed = parse(&target, &result, &viewer).map_err(|_| UNCONFIRMED)?;
    if !update.operation.confirmed(&observed, &result) {
        return Err(UNCONFIRMED.into());
    }
    Ok(())
}
#[cfg(test)]
mod tests;
