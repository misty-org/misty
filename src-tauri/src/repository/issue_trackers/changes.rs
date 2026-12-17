//! Adapted from Orca's linear-issue-mutations and jira-issue-mutations
//! at 298e0587. MIT © 2026 Lovecast Inc. See NOTICE.
use super::{provider, Owner, StoredTrackerAuth};
use reqwest::RequestBuilder;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::{LazyLock, Mutex},
    time::Instant,
};
mod jira;
mod linear;
#[cfg(test)]
mod tests;

const STALE: &str = "Reopen the issue. The tracker account, destination or revision changed.";
const INVALID: &str = "Choose an available destination and valid issue fields.";
const UNKNOWN: &str = "Could not verify the change. Check the tracker before retrying.";
const DENIED: &str = "Could not read the issue, project or tracker account.";

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Target {
    Create { key: String },
    Edit { key: String, id: String },
}
impl Target {
    fn key(&self) -> &str {
        match self {
            Self::Create { key } | Self::Edit { key, .. } => key,
        }
    }
    fn valid(&self) -> bool {
        let key = self.key();
        if key != key.to_ascii_uppercase() {
            return false;
        }
        match self {
            Self::Create { .. } => key.len() <= 64 && provider::key(&format!("{key}-1")),
            Self::Edit { id, .. } => provider::atom(id) && provider::key(key),
        }
    }
}

#[derive(Serialize)]
struct IssueType {
    id: String,
    name: String,
}
// The Jira action ID differs from its destination status. Never accept
// either destination or display labels from a renderer.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Transition {
    id: String,
    name: String,
    to_id: String,
    to: String,
}
#[derive(Serialize)]
struct Workflow {
    id: String,
    name: String,
    options: Vec<Transition>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Editor {
    viewer: String,
    project: String,
    title: String,
    description: Option<String>,
    priority: Option<u8>,
    types: Vec<IssueType>,
    workflow: Option<Workflow>,
    revision: String,
    ticket: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Change {
    target: Target,
    ticket: String,
    revision: String,
    title: String,
    description: Option<String>,
    priority: Option<u8>,
    issue_type: Option<String>,
    transition_id: Option<String>,
}

impl Change {
    fn transition<'a>(&self, editor: &'a Editor) -> Result<Option<&'a Transition>, &'static str> {
        let Some(id) = &self.transition_id else {
            return Ok(None);
        };
        let workflow = editor.workflow.as_ref().ok_or(INVALID)?;
        let mut options = workflow.options.iter().filter(|v| v.id == *id);
        let selected = options.next().ok_or(INVALID)?;
        // Jira transitions require a separate POST. Never silently issue
        // two mutations for one review, even if a client bypasses the UI.
        if options.next().is_some()
            || selected.to_id == workflow.id
            || !matches!(self.target, Target::Edit { .. })
            || (editor.priority.is_none()
                && (self.title != editor.title || self.description != editor.description))
        {
            return Err(INVALID);
        }
        Ok(Some(selected))
    }
}

struct Snapshot {
    editor: Editor,
    actor: String,
    destination: String,
    updated: String,
}

fn text(value: &Value) -> Result<&str, &'static str> {
    value
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 512 && !s.chars().any(char::is_control))
        .ok_or(DENIED)
}
fn identifier(value: &Value) -> Result<&str, &'static str> {
    text(value)
        .ok()
        .filter(|id| provider::atom(id))
        .ok_or(DENIED)
}

fn validate(change: &Change, old: &Editor) -> Result<(), &'static str> {
    let status_change = change.transition(old)?.is_some();
    if ((!status_change || change.title != old.title)
        && (change.title.trim().is_empty()
            || change.title.trim() != change.title
            || change.title.chars().count() > 255
            || change.title.chars().any(char::is_control)))
        || change.description.is_some() != old.description.is_some()
        || change
            .description
            .as_ref()
            .is_some_and(|s| s.len() > 32_000 || s.contains('\0') || s.contains('\r'))
        || change.priority.is_some() != old.priority.is_some()
        || change.priority.is_some_and(|n| n > 4)
        || match &change.issue_type {
            Some(id) => !old.types.iter().any(|v| v.id == *id),
            None => !old.types.is_empty(),
        }
        || (!status_change
            && change.title == old.title
            && change.description == old.description
            && change.priority == old.priority)
    {
        return Err(INVALID);
    }
    Ok(())
}

#[cfg(not(test))]
async fn request(req: RequestBuilder, empty: bool) -> Result<Value, String> {
    if !empty {
        return provider::read(req).await.map_err(|_| DENIED.into());
    }
    // A successful Jira edit returns 204. Verify it with a separate read.
    let response = req.send().await.map_err(|_| UNKNOWN)?;
    if !response.status().is_success() {
        return Err(UNKNOWN.into());
    }
    Ok(Value::Null)
}
#[cfg(test)]
async fn request(req: RequestBuilder, empty: bool) -> Result<Value, String> {
    tests::respond(req.build().map_err(|_| DENIED)?, empty)
}

// Keep one-use edit tickets in memory. No credential, path or issue contents
// enter the ledger. A lost response cannot cause an automatic second create.
#[derive(Default)]
struct Tickets {
    entries: HashMap<String, (Instant, String)>,
    writing: HashSet<String>,
}
static LEDGER: LazyLock<Mutex<Tickets>> = LazyLock::new(Default::default);
fn issue(revision: &str) -> Result<String, &'static str> {
    let mut tickets = LEDGER.lock().map_err(|_| STALE)?;
    tickets
        .entries
        .retain(|_, (created, _)| created.elapsed().as_secs() < 1800);
    if tickets.entries.len() >= 256 {
        if let Some(old) = tickets
            .entries
            .iter()
            .min_by_key(|(_, v)| v.0)
            .map(|(k, _)| k.clone())
        {
            tickets.entries.remove(&old);
        }
    }
    let id = uuid::Uuid::new_v4().to_string();
    tickets
        .entries
        .insert(id.clone(), (Instant::now(), revision.into()));
    Ok(id)
}
struct Write(String);
impl Write {
    fn take(change: &Change) -> Result<Self, &'static str> {
        let mut tickets = LEDGER.lock().map_err(|_| STALE)?;
        let (created, expected) = tickets.entries.remove(&change.ticket).ok_or(STALE)?;
        if created.elapsed().as_secs() >= 1800
            || expected != change.revision
            || !tickets.writing.insert(expected.clone())
        {
            return Err(STALE);
        }
        Ok(Self(expected))
    }
}
impl Drop for Write {
    fn drop(&mut self) {
        if let Ok(mut tickets) = LEDGER.lock() {
            tickets.writing.remove(&self.0);
        }
    }
}

async fn load(auth: &StoredTrackerAuth, scope: &str, target: &Target) -> Result<Snapshot, String> {
    if !target.valid() {
        return Err(INVALID.into());
    }
    let mut snapshot = match auth.provider.as_str() {
        "linear" => linear::load(auth, target).await?,
        "jira" => jira::load(auth, target).await?,
        _ => return Err(INVALID.into()),
    };
    let binding = serde_json::to_vec(&(
        scope,
        &auth.connection_id,
        &auth.provider,
        &auth.site_url,
        &auth.cloud_id,
        target,
        &snapshot.actor,
        &snapshot.destination,
        &snapshot.updated,
        &snapshot.editor,
    ))
    .map_err(|_| INVALID)?;
    if binding
        .windows(auth.access_token.len().max(1))
        .any(|v| v == auth.access_token.as_bytes())
    {
        return Err(DENIED.into());
    }
    snapshot.editor.revision = blake3::hash(&binding).to_hex().to_string();
    Ok(snapshot)
}

#[tauri::command]
pub async fn repo_issue_tracker_prepare<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    scope: String,
    connection_id: String,
    provider: String,
    target: Target,
) -> Result<Editor, String> {
    let owner = Owner::checked(&webview, &scope)?;
    let auth = owner.require(&provider, &connection_id).await?;
    let mut editor = load(&auth, &scope, &target).await?.editor;
    owner.require(&provider, &connection_id).await?;
    editor.ticket = issue(&editor.revision)?;
    Ok(editor)
}

#[tauri::command]
pub async fn repo_issue_tracker_apply<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    scope: String,
    connection_id: String,
    provider: String,
    change: Change,
) -> Result<String, String> {
    let owner = Owner::checked(&webview, &scope)?;
    let auth = owner.require(&provider, &connection_id).await?;
    let _write = Write::take(&change)?;
    let snapshot = load(&auth, &scope, &change.target).await?;
    if change.revision != snapshot.editor.revision {
        return Err(STALE.into());
    }
    validate(&change, &snapshot.editor)?;
    owner.require(&provider, &connection_id).await?;
    let key = match provider.as_str() {
        "linear" => linear::apply(&auth, &snapshot, &change).await?,
        "jira" => jira::apply(&owner, &auth, &snapshot, &change).await?,
        _ => return Err(INVALID.into()),
    };
    owner
        .require(&provider, &connection_id)
        .await
        .map_err(|_| UNKNOWN)?;
    Ok(key)
}
