//! Persisted ring-buffer log of approval decisions (guardrails, plain-word rules, judge model,
//! and user answers). Retains the last 200 decisions per account across restarts with secrets
//! redacted before persistence.

use std::sync::OnceLock;

use misty_agents::engine::redact::{clip, redact_secrets};
use misty_core::clock::now_ms;
use misty_core::storage::store::Store;
use regex::Regex;
use rusqlite::{params, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{Runtime, State, Webview};

use crate::app::runtime::MistyRuntime;

pub const MAX_DECISIONS: usize = 200;
const MAX_SUMMARY_CHARS: usize = 400;
const MAX_REASON_CHARS: usize = 600;
const MAX_RULE_CHARS: usize = 400;

fn db_err(error: rusqlite::Error) -> String {
    error.to_string()
}

fn ensure_schema(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS approval_decision_log (
            id TEXT PRIMARY KEY,
            account TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            conversation_id TEXT NOT NULL DEFAULT '',
            run_id TEXT NOT NULL DEFAULT '',
            folder TEXT NOT NULL DEFAULT '',
            engine TEXT NOT NULL DEFAULT '',
            tool TEXT NOT NULL,
            summary TEXT NOT NULL,
            decision TEXT NOT NULL,
            source TEXT NOT NULL,
            reason TEXT NOT NULL DEFAULT '',
            rule_matched TEXT,
            auto_approved INTEGER NOT NULL DEFAULT 0,
            hardcoded_guardrail INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_approval_decision_log_account_time
            ON approval_decision_log (account, created_at DESC, id DESC);",
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoggedDecision {
    Allow,
    Ask,
    Deny,
}

impl LoggedDecision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Deny => "deny",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "allow" | "allowed" => Some(Self::Allow),
            "ask" | "asked" => Some(Self::Ask),
            "deny" | "denied" | "refuse" | "refused" => Some(Self::Deny),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionSource {
    Guardrail,
    Rule,
    Judge,
    User,
}

impl DecisionSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Guardrail => "guardrail",
            Self::Rule => "rule",
            Self::Judge => "judge",
            Self::User => "user",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "guardrail" => Self::Guardrail,
            "rule" => Self::Rule,
            "judge" => Self::Judge,
            _ => Self::User,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalDecisionEntry {
    pub id: String,
    pub created_at: i64,
    pub conversation_id: String,
    pub run_id: String,
    pub folder: String,
    pub engine: String,
    pub tool: String,
    pub summary: String,
    pub decision: LoggedDecision,
    pub source: DecisionSource,
    pub reason: String,
    pub rule_matched: Option<String>,
    pub auto_approved: bool,
    pub hardcoded_guardrail: bool,
}

pub(crate) struct NewDecision<'a> {
    pub(crate) account: &'a str,
    pub(crate) conversation_id: &'a str,
    pub(crate) run_id: &'a str,
    pub(crate) folder: &'a str,
    pub(crate) engine: &'a str,
    pub(crate) tool: &'a str,
    pub(crate) summary: &'a str,
    pub(crate) decision: LoggedDecision,
    pub(crate) source: DecisionSource,
    pub(crate) reason: &'a str,
    pub(crate) rule_matched: Option<&'a str>,
    pub(crate) auto_approved: bool,
    pub(crate) hardcoded_guardrail: bool,
}

pub(crate) fn redact_text(raw: &str, max_chars: usize) -> String {
    static EXTRA_SECRETS: OnceLock<Vec<Regex>> = OnceLock::new();
    let patterns = EXTRA_SECRETS.get_or_init(|| {
        [
            r"(?i)(?:password|passwd|passcode|secret|client_secret|refresh_token|access_token|session_cookie)\s*[=:]\s*\S+",
            r"(?i)authorization\s*:\s*(?:basic|bearer|token)\s+\S+",
            r"(?i)https?://[^/\s:@]+:[^/\s@]+@",
        ]
        .iter()
        .filter_map(|pat| Regex::new(pat).ok())
        .collect()
    });
    let mut text = redact_secrets(raw);
    for pat in patterns {
        text = pat.replace_all(&text, "***").into_owned();
    }
    clip(text.trim(), max_chars)
}

/// Formats a compact, secret-redacted summary of a tool call for the judge and decision log.
pub(crate) fn summarize_tool_call(tool: &str, input: &Value) -> String {
    let command = input["command"]
        .as_str()
        .or_else(|| input["cmd"].as_str())
        .or_else(|| input.pointer("/rawInput/command").and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(cmd) = command {
        return redact_text(&format!("{tool}: {cmd}"), MAX_SUMMARY_CHARS);
    }

    if let Some(path) = ["file_path", "notebook_path", "path"]
        .iter()
        .find_map(|key| input.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return redact_text(&format!("{tool}: {path}"), MAX_SUMMARY_CHARS);
    }

    if let Some(changes) = input["changes"].as_array().filter(|arr| !arr.is_empty()) {
        let paths: Vec<&str> = changes
            .iter()
            .filter_map(|item| item["path"].as_str())
            .take(5)
            .collect();
        if !paths.is_empty() {
            return redact_text(&format!("{tool}: {}", paths.join(", ")), MAX_SUMMARY_CHARS);
        }
    }

    if let Some(url) = input["url"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return redact_text(&format!("{tool}: {url}"), MAX_SUMMARY_CHARS);
    }

    if let Some(goal) = input["goal"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return redact_text(&format!("{tool}: {goal}"), MAX_SUMMARY_CHARS);
    }

    if let Some(action) = input["action"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let fields = super::tool_question::shown_fields(input);
        let joined = if fields.is_empty() {
            format!("{tool}.{action}")
        } else {
            format!(
                "{tool}.{action} ({})",
                fields.into_iter().take(4).collect::<Vec<_>>().join(", ")
            )
        };
        return redact_text(&joined, MAX_SUMMARY_CHARS);
    }

    let fields = super::tool_question::shown_fields(input);
    if fields.is_empty() {
        return redact_text(tool, MAX_SUMMARY_CHARS);
    }
    redact_text(
        &format!(
            "{tool}: {}",
            fields.into_iter().take(4).collect::<Vec<_>>().join(", ")
        ),
        MAX_SUMMARY_CHARS,
    )
}

pub(crate) fn record(store: &Store, new: NewDecision<'_>) -> Result<ApprovalDecisionEntry, String> {
    let account = if new.account.trim().is_empty() {
        "local"
    } else {
        new.account.trim()
    };
    let entry = ApprovalDecisionEntry {
        id: format!("dec_{}", uuid::Uuid::new_v4().simple()),
        created_at: now_ms(),
        conversation_id: clip(new.conversation_id.trim(), 160),
        run_id: clip(new.run_id.trim(), 160),
        folder: clip(new.folder.trim(), 512),
        engine: clip(new.engine.trim(), 64),
        tool: clip(new.tool.trim(), 128),
        summary: redact_text(new.summary, MAX_SUMMARY_CHARS),
        decision: new.decision,
        source: new.source,
        reason: redact_text(new.reason, MAX_REASON_CHARS),
        rule_matched: new
            .rule_matched
            .map(|rule| redact_text(rule, MAX_RULE_CHARS))
            .filter(|rule| !rule.is_empty()),
        auto_approved: new.auto_approved,
        hardcoded_guardrail: new.hardcoded_guardrail,
    };

    let mut conn = store.connect().map_err(db_err)?;
    ensure_schema(&conn).map_err(db_err)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db_err)?;
    tx.execute(
        "INSERT INTO approval_decision_log (
            id, account, created_at, conversation_id, run_id, folder, engine,
            tool, summary, decision, source, reason, rule_matched,
            auto_approved, hardcoded_guardrail
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            entry.id,
            account,
            entry.created_at,
            entry.conversation_id,
            entry.run_id,
            entry.folder,
            entry.engine,
            entry.tool,
            entry.summary,
            entry.decision.as_str(),
            entry.source.as_str(),
            entry.reason,
            entry.rule_matched,
            i64::from(entry.auto_approved),
            i64::from(entry.hardcoded_guardrail),
        ],
    )
    .map_err(db_err)?;
    tx.execute(
        "DELETE FROM approval_decision_log
         WHERE account = ?1
           AND id NOT IN (
               SELECT id FROM approval_decision_log
               WHERE account = ?1
               ORDER BY created_at DESC, id DESC
               LIMIT ?2
           )",
        params![account, MAX_DECISIONS as i64],
    )
    .map_err(db_err)?;
    tx.commit().map_err(db_err)?;
    Ok(entry)
}

pub(crate) fn list(
    store: &Store,
    account: &str,
    decision_filter: Option<LoggedDecision>,
    query: Option<&str>,
    limit: usize,
) -> Result<Vec<ApprovalDecisionEntry>, String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_schema(&conn).map_err(db_err)?;
    let cap = limit.clamp(1, MAX_DECISIONS);
    let needle = query
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase());

    let mut stmt = conn
        .prepare(
            "SELECT id, created_at, conversation_id, run_id, folder, engine,
                    tool, summary, decision, source, reason, rule_matched,
                    auto_approved, hardcoded_guardrail
             FROM approval_decision_log
             WHERE account = ?1
             ORDER BY created_at DESC, id DESC
             LIMIT ?2",
        )
        .map_err(db_err)?;

    let rows = stmt
        .query_map(params![account, MAX_DECISIONS as i64], |row| {
            let decision_raw: String = row.get(8)?;
            let source_raw: String = row.get(9)?;
            Ok(ApprovalDecisionEntry {
                id: row.get(0)?,
                created_at: row.get(1)?,
                conversation_id: row.get(2)?,
                run_id: row.get(3)?,
                folder: row.get(4)?,
                engine: row.get(5)?,
                tool: row.get(6)?,
                summary: row.get(7)?,
                decision: LoggedDecision::parse(&decision_raw).unwrap_or(LoggedDecision::Ask),
                source: DecisionSource::parse(&source_raw),
                reason: row.get(10)?,
                rule_matched: row.get(11)?,
                auto_approved: row.get::<_, i64>(12)? != 0,
                hardcoded_guardrail: row.get::<_, i64>(13)? != 0,
            })
        })
        .map_err(db_err)?;

    let mut out = Vec::new();
    for row in rows {
        let entry = row.map_err(db_err)?;
        if let Some(wanted) = decision_filter {
            if entry.decision != wanted {
                continue;
            }
        }
        if let Some(ref q) = needle {
            let matches = entry.tool.to_ascii_lowercase().contains(q)
                || entry.summary.to_ascii_lowercase().contains(q)
                || entry.reason.to_ascii_lowercase().contains(q)
                || entry.folder.to_ascii_lowercase().contains(q)
                || entry.conversation_id.to_ascii_lowercase().contains(q)
                || entry
                    .rule_matched
                    .as_deref()
                    .is_some_and(|r| r.to_ascii_lowercase().contains(q));
            if !matches {
                continue;
            }
        }
        out.push(entry);
        if out.len() >= cap {
            break;
        }
    }
    Ok(out)
}

pub(crate) fn clear(store: &Store, account: &str) -> Result<(), String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_schema(&conn).map_err(db_err)?;
    conn.execute(
        "DELETE FROM approval_decision_log WHERE account = ?1",
        [account],
    )
    .map_err(db_err)?;
    Ok(())
}

#[tauri::command]
pub async fn approval_decisions_list<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, MistyRuntime>,
    account: Option<String>,
    decision: Option<String>,
    query: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<ApprovalDecisionEntry>, String> {
    let account = super::auto_policy::resolve_window_account(&webview, account)?;
    let decision_filter = match decision.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None | Some("all") => None,
        Some(raw) => Some(
            LoggedDecision::parse(raw)
                .ok_or_else(|| format!("Unknown decision filter “{raw}”."))?,
        ),
    };
    let store = state.environment.store();
    let cap = limit.unwrap_or(MAX_DECISIONS);
    tokio::task::spawn_blocking(move || {
        list(&store, &account, decision_filter, query.as_deref(), cap)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn approval_decisions_clear<R: Runtime>(
    webview: Webview<R>,
    state: State<'_, MistyRuntime>,
    account: Option<String>,
) -> Result<(), String> {
    let account = super::auto_policy::resolve_window_account(&webview, account)?;
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || clear(&store, &account))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn ring_buffer_retains_last_200_decisions_per_account() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("misty.db"));

        for i in 0..225 {
            record(
                &store,
                NewDecision {
                    account: "acct-a",
                    conversation_id: "conv-1",
                    run_id: "run-1",
                    folder: "/tmp/repo",
                    engine: "claude",
                    tool: "shell.run",
                    summary: &format!("cargo test #{i}"),
                    decision: LoggedDecision::Allow,
                    source: DecisionSource::Judge,
                    reason: "Safe test invocation",
                    rule_matched: None,
                    auto_approved: true,
                    hardcoded_guardrail: false,
                },
            )
            .unwrap();
        }
        record(
            &store,
            NewDecision {
                account: "acct-b",
                conversation_id: "conv-2",
                run_id: "run-2",
                folder: "/tmp/other",
                engine: "codex",
                tool: "shell.run",
                summary: "npm test",
                decision: LoggedDecision::Ask,
                source: DecisionSource::Rule,
                reason: "Matched ask rule",
                rule_matched: Some("Ask before npm"),
                auto_approved: false,
                hardcoded_guardrail: false,
            },
        )
        .unwrap();

        let all_a = list(&store, "acct-a", None, None, 500).unwrap();
        assert_eq!(all_a.len(), MAX_DECISIONS);
        let all_b = list(&store, "acct-b", None, None, 500).unwrap();
        assert_eq!(all_b.len(), 1);
    }

    #[test]
    fn redacts_secrets_from_summaries_and_reasons() {
        let summary = summarize_tool_call(
            "shell.run",
            &json!({ "command": "curl -H 'Authorization: Bearer supersecret123' https://user:pass99@api.example/v1?api_key=sk-test_987654321" }),
        );
        assert!(!summary.contains("supersecret123"), "{summary}");
        assert!(!summary.contains("pass99"), "{summary}");
        assert!(!summary.contains("sk-test_987654321"), "{summary}");
    }

    #[test]
    fn filters_by_decision_and_search_query() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("misty.db"));
        record(
            &store,
            NewDecision {
                account: "me",
                conversation_id: "c1",
                run_id: "r1",
                folder: "/repo/alpha",
                engine: "claude",
                tool: "shell.run",
                summary: "cargo check",
                decision: LoggedDecision::Allow,
                source: DecisionSource::Judge,
                reason: "Read-only typecheck",
                rule_matched: None,
                auto_approved: true,
                hardcoded_guardrail: false,
            },
        )
        .unwrap();
        record(
            &store,
            NewDecision {
                account: "me",
                conversation_id: "c2",
                run_id: "r2",
                folder: "/repo/beta",
                engine: "claude",
                tool: "shell.run",
                summary: "git push origin main",
                decision: LoggedDecision::Ask,
                source: DecisionSource::Guardrail,
                reason: "Pushing commits asks first",
                rule_matched: None,
                auto_approved: false,
                hardcoded_guardrail: true,
            },
        )
        .unwrap();

        let only_ask = list(&store, "me", Some(LoggedDecision::Ask), None, 50).unwrap();
        assert_eq!(only_ask.len(), 1);
        assert_eq!(only_ask[0].summary, "git push origin main");

        let searched = list(&store, "me", None, Some("cargo"), 50).unwrap();
        assert_eq!(searched.len(), 1);
        assert_eq!(searched[0].summary, "cargo check");
    }
}
