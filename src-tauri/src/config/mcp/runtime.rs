// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.

use super::{now_ms, McpRuntimeEntry, McpRuntimeSection};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

#[derive(Clone)]
struct Snapshot {
    run_id: String,
    session_id: Option<String>,
    collected_at: i64,
    ended: bool,
    entries: Arc<Vec<McpRuntimeEntry>>,
}

struct Registration {
    workspace: String,
    report: Option<Snapshot>,
}

#[derive(Default)]
struct Reports {
    sessions: HashMap<String, Registration>,
    latest: HashMap<String, Snapshot>,
}

static REPORTS: LazyLock<parking_lot::Mutex<Reports>> = LazyLock::new(Default::default);

pub fn register_run(run_id: &str, workspace: &str) {
    if run_id.is_empty() || workspace.is_empty() {
        return;
    }
    REPORTS.lock().sessions.insert(
        run_id.to_string(),
        Registration {
            workspace: workspace.to_string(),
            report: None,
        },
    );
}

// The existing settings inventory keeps the last workspace observation.
// An individual chat can ask only for its own live launch, never that fallback.
pub(crate) fn session_report(run_id: &str) -> Option<(i64, Arc<Vec<McpRuntimeEntry>>)> {
    let reports = REPORTS.lock();
    let snapshot = reports.sessions.get(run_id)?.report.as_ref()?;
    Some((snapshot.collected_at, snapshot.entries.clone()))
}

pub fn record_from_run(
    run_id: &str,
    session_id: Option<&str>,
    servers: Vec<(String, Option<String>)>,
    tools: Vec<String>,
) {
    let Some(workspace) = REPORTS
        .lock()
        .sessions
        .get(run_id)
        .map(|r| r.workspace.clone())
    else {
        return;
    };
    let entries: Vec<McpRuntimeEntry> = servers
        .into_iter()
        .map(|(name, status)| {
            let prefix = format!("mcp__{name}__");
            let mut tool_names: Vec<String> = tools
                .iter()
                .filter_map(|tool| {
                    if tool
                        .get(..prefix.len())
                        .is_some_and(|s| s.eq_ignore_ascii_case(&prefix))
                    {
                        Some(tool[prefix.len()..].to_string())
                    } else {
                        None
                    }
                })
                .collect();
            tool_names.sort();
            tool_names.dedup();
            McpRuntimeEntry {
                builtin: name == crate::config::mcp::MISTY_SERVER_NAME,
                name,
                status,
                tool_names,
                resources_count: 0,
                templates_count: 0,
            }
        })
        .collect();
    let collected_at = now_ms();
    let mut reports = REPORTS.lock();
    let Some(registered) = reports
        .sessions
        .get_mut(run_id)
        .filter(|r| r.workspace == workspace)
    else {
        return;
    };
    let snapshot = Snapshot {
        run_id: run_id.to_owned(),
        session_id: session_id.map(str::to_string),
        collected_at,
        ended: false,
        entries: Arc::new(entries),
    };
    registered.report = Some(snapshot.clone());
    if reports
        .latest
        .get(&workspace)
        .is_none_or(|existing| collected_at >= existing.collected_at)
    {
        reports.latest.insert(workspace, snapshot);
    }
}

pub fn mark_run_ended(run_id: &str) {
    let mut reports = REPORTS.lock();
    let Some(registered) = reports.sessions.remove(run_id) else {
        return;
    };
    if let Some(snapshot) = reports.latest.get_mut(&registered.workspace) {
        if snapshot.run_id == run_id {
            snapshot.ended = true;
        }
    }
}

pub fn claude_section(workspace: Option<&str>) -> McpRuntimeSection {
    let Some(workspace) = workspace else {
        return McpRuntimeSection {
            status: "no_session".to_string(),
            reason: None,
            workspace: None,
            session_id: None,
            collected_at: None,
            entries: Vec::new(),
        };
    };
    match REPORTS.lock().latest.get(workspace).cloned() {
        Some(snapshot) => McpRuntimeSection {
            status: if snapshot.ended {
                "session_ended"
            } else {
                "ready"
            }
            .to_string(),
            reason: None,
            workspace: Some(workspace.to_string()),
            session_id: snapshot.session_id,
            collected_at: Some(snapshot.collected_at),
            entries: snapshot.entries.as_ref().clone(),
        },
        None => McpRuntimeSection {
            status: "no_session".to_string(),
            reason: None,
            workspace: Some(workspace.to_string()),
            session_id: None,
            collected_at: None,
            entries: Vec::new(),
        },
    }
}
