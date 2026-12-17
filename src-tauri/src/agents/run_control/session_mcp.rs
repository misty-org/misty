// Adapted from Orca structured-agent-session-mcp.ts, status operation only.
// Read the launch report already emitted locally. Never query a provider,
// start a process, reload config, or return sessions, inputs, URLs or errors.
use super::windows::account_of_window;
use crate::{
    app::runtime::MistyRuntime,
    browser::{app_windows, profiles},
    config::mcp::{runtime::session_report, McpRuntimeEntry},
    engines::claude_core,
};
use serde::{Deserialize, Serialize};
use tauri::{Manager, Runtime, Webview};

const CHANGED: &str = "The chat or window changed. Reopen session tools.";
const UNAVAILABLE: &str = "Session tools are unavailable.";
const SERVER_LIMIT: usize = 128;
const TOOL_LIMIT: usize = 1024;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    account: String,
    profile: String,
    space_id: Option<String>,
    window_id: String,
    conversation_id: String,
}

impl Request {
    fn verify(&self, label: &str, epoch: u64) -> Result<(), String> {
        let current = app_windows::current_scope();
        let owner = if current == app_windows::LOCAL_SCOPE {
            "local"
        } else {
            current.rsplit_once('|').map(|(_, a)| a).ok_or(CHANGED)?
        };
        let window = app_windows::window_state(label).ok_or(CHANGED)?;
        if !app_windows::is_person_window(label)
            || owner.is_empty()
            || self.account != owner
            || self.profile.is_empty()
            || self.profile != window.profile
            || self.window_id.is_empty()
            || self.window_id != window.window_id
            || self.space_id.as_ref().is_some_and(String::is_empty)
            || self.space_id != window.space
            || self.conversation_id.trim().is_empty()
            || account_of_window(label).as_ref() != Some(&self.account)
            || profiles::account_epoch() != epoch
        {
            return Err(CHANGED.into());
        }
        Ok(())
    }

    fn authorized(&self, db: &rusqlite::Connection, run: &str) -> Result<bool, String> {
        db.query_row(
            "SELECT EXISTS (
            SELECT 1 FROM agent_run_ledger WHERE run_id=?1 AND account=?2 AND usage_profile=?3
            AND usage_space=?4 AND conversation_id=?5 AND engine='claude')",
            rusqlite::params![
                run,
                self.account,
                self.profile,
                self.space_id.as_deref().unwrap_or(""),
                self.conversation_id
            ],
            |row| row.get(0),
        )
        .map_err(|_| UNAVAILABLE.into())
    }
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
struct Server {
    name: String,
    status: &'static str,
    builtin: bool,
    tools: Vec<String>,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    active: bool,
    collected_at: Option<i64>,
    filtered: bool,
    servers: Vec<Server>,
}

fn safe_name(text: &str) -> bool {
    // CLI labels are untrusted. Avoid free text, paths, domains, auth payloads,
    // compound server separators and high-entropy token-shaped chunks.
    !text.is_empty()
        && text.len() <= 80
        && text.as_bytes()[0].is_ascii_alphabetic()
        && text
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        && text
            .split(['-', '_'])
            .all(|part| !part.is_empty() && part.len() <= 24)
        && !crate::agents::local_drafts::sensitive(text)
}

fn presentation(at: i64, entries: &[McpRuntimeEntry]) -> Report {
    let mut report = Report {
        active: true,
        collected_at: Some(at),
        ..Report::default()
    };
    let mut remaining = TOOL_LIMIT;
    let mut counts = std::collections::HashMap::new();
    for entry in entries.iter().filter(|entry| safe_name(&entry.name)) {
        *counts
            .entry(entry.name.to_ascii_lowercase())
            .or_insert(0usize) += 1;
    }
    for entry in entries {
        if report.servers.len() == SERVER_LIMIT {
            report.filtered = true;
            break;
        }
        // Disallow ambiguous case-only duplicates. CLI tool prefixes ignore case.
        if !safe_name(&entry.name) || counts.get(&entry.name.to_ascii_lowercase()) != Some(&1) {
            report.filtered = true;
            continue;
        }
        let status = match entry.status.as_deref() {
            Some("connected") => "connected",
            Some("pending") => "pending",
            Some("disabled") => "disabled",
            Some("needs-auth" | "needs_auth") => "needs-auth",
            Some("failed") => "failed",
            Some("not-started") => "not-started",
            _ => "unreported",
        };
        let mut tools = Vec::new();
        for name in &entry.tool_names {
            if remaining == 0 {
                report.filtered = true;
                break;
            }
            if !safe_name(name) {
                report.filtered = true;
                continue;
            }
            remaining -= 1;
            tools.push(name.clone());
        }
        report.servers.push(Server {
            name: entry.name.clone(),
            status,
            builtin: entry.builtin,
            tools,
        });
    }
    report
}

// Acquire the live launch before opening SQLite and re-check it after reading.
// A replacement session in the same conversation must start with a fresh report.
async fn read<R: Runtime>(
    webview: Webview<R>,
    request: Request,
    current: impl Fn() -> Option<String> + Send,
) -> Result<Report, String> {
    let epoch = profiles::account_epoch();
    request.verify(webview.label(), epoch)?;
    let Some(run) = current().filter(|run| !run.is_empty()) else {
        return Ok(Report::default());
    };
    let store = webview
        .app_handle()
        .state::<MistyRuntime>()
        .environment
        .store();
    let checked = request.clone();
    let launch = run.clone();
    let snapshot = tokio::task::spawn_blocking(move || {
        let db = store.connect().map_err(|_| UNAVAILABLE)?;
        if !checked.authorized(&db, &launch)? {
            return Err(CHANGED.to_string());
        }
        let report = match session_report(&launch) {
            Some((at, entries)) => presentation(at, &entries),
            None => Report {
                active: true,
                ..Report::default()
            },
        };
        Ok(report)
    })
    .await
    .map_err(|_| UNAVAILABLE)??;
    request.verify(webview.label(), epoch)?;
    if current().as_ref() != Some(&run) {
        return Err(CHANGED.into());
    }
    Ok(snapshot)
}

#[tauri::command]
pub async fn agent_session_mcp_status<R: Runtime>(
    webview: Webview<R>,
    request: Request,
) -> Result<Report, String> {
    let account = request.account.clone();
    let chat = request.conversation_id.clone();
    read(webview, request, move || {
        claude_core::mcp_session_run(&account, &chat)
    })
    .await
}

#[cfg(test)]
#[path = "session_mcp_tests.rs"]
mod tests;
