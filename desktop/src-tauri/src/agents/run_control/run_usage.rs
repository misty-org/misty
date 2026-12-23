// Only normalized counters from the local engine bridge belong here. Neither prompts,
// arbitrary CLI files nor thread identifiers are part of the usage dashboard response.
use super::*;
use crate::browser::app_windows;
use serde::Deserialize;

const MAX_SAMPLES: usize = 50_000;

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    input: u64,
    output: u64,
    cache_read: u64,
    cache_write: u64,
    reasoning: u64,
    cost_usd: Option<f64>,
    thread_total: Option<u64>,
}

pub(super) fn model(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 160 && !s.chars().any(char::is_control))
}

impl Snapshot {
    fn update(&mut self, event: &Value) -> bool {
        if event["contextOnly"] == true {
            return false;
        }
        // Codex reports the last call with a monotonic thread counter. Ignore
        // repeated frames and never bill for earlier turns in a resumed session.
        let counter = event["threadTotal"].as_u64();
        if counter.is_some() && counter <= self.thread_total {
            return false;
        }
        let mut changed = false;
        let mut update = |field: &mut u64, key: &str| {
            if let Some(value) = event[key].as_u64().filter(|v| *v <= 1_000_000_000_000) {
                *field = if counter.is_some() {
                    field.saturating_add(value)
                } else {
                    value
                };
                changed = true;
            }
        };
        update(&mut self.input, "input");
        update(&mut self.output, "output");
        update(&mut self.cache_read, "cacheRead");
        update(&mut self.cache_write, "cacheWrite");
        update(&mut self.reasoning, "reasoning");
        self.reasoning = self.reasoning.min(self.output);
        if let Some(cost) = event["costUsd"]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.0)
        {
            self.cost_usd = Some(cost);
            changed = true;
        }
        if changed && counter.is_some() {
            self.thread_total = counter;
        }
        changed
    }
}

pub(super) fn record(db: &Connection, run: &str, event: &Value) -> rusqlite::Result<()> {
    let name = model(&event["model"]);
    if event["type"] != "usage.updated" {
        if let Some(name) = name {
            db.execute(
                "UPDATE agent_run_ledger SET usage_model=?2 WHERE run_id=?1",
                params![run, name],
            )?;
        }
        return Ok(());
    }
    let Some(saved) = db
        .query_row(
            "SELECT usage_snapshot FROM agent_run_ledger WHERE run_id=?1",
            [run],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()?
    else {
        return Ok(());
    };
    let mut snapshot: Snapshot = saved
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if snapshot.update(event) {
        db.execute("UPDATE agent_run_ledger SET usage_snapshot=?2, usage_model=COALESCE(?3,usage_model) WHERE run_id=?1",
            params![run,serde_json::to_string(&snapshot).map_err(|e|rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,name])?;
    }
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Sample {
    timestamp_ms: i64,
    provider: String,
    model: String,
    input: u64,
    cache_read: u64,
    cache_write: u64,
    output: u64,
    reasoning: u64,
    cost_usd: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageHistory {
    samples: Vec<Sample>,
    truncated: bool,
}

fn history(
    db: &Connection,
    account: &str,
    profile: &str,
    space: Option<&str>,
    now: i64,
) -> rusqlite::Result<UsageHistory> {
    let mut statement = db.prepare(
        "SELECT started_at, engine, COALESCE(usage_model,'Unknown model'), usage_snapshot
         FROM agent_run_ledger
         WHERE account=?1 AND usage_profile=?2 AND (?3 IS NULL OR usage_space=?3) AND usage_snapshot IS NOT NULL
             AND started_at BETWEEN ?4 AND ?5 ORDER BY started_at DESC LIMIT ?6",
    )?;
    let rows = statement.query_map(
        params![
            account,
            profile,
            space,
            now - KEPT_DAYS * 86_400_000,
            now,
            MAX_SAMPLES + 1
        ],
        |row| {
            let json: String = row.get(3)?;
            let s: Snapshot = serde_json::from_str(&json).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    3,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?;
            Ok(Sample {
                timestamp_ms: row.get(0)?,
                provider: row.get(1)?,
                model: row.get(2)?,
                input: s.input,
                cache_read: s.cache_read,
                cache_write: s.cache_write,
                output: s.output,
                reasoning: s.reasoning,
                cost_usd: s.cost_usd,
            })
        },
    )?;
    let mut samples = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    let truncated = samples.len() > MAX_SAMPLES;
    samples.truncate(MAX_SAMPLES);
    Ok(UsageHistory { samples, truncated })
}

fn owner(label: &str) -> Result<(String, String, String), String> {
    let Some(state) =
        app_windows::window_state(label).filter(|_| app_windows::is_person_window(label))
    else {
        return Err("Only a profile window can view usage.".into());
    };
    let account = account_of_window(label)
        .filter(|s| !s.is_empty())
        .ok_or("This window has no account.")?;
    Ok((account, state.profile, state.space.unwrap_or_default()))
}

#[tauri::command]
pub async fn agent_run_usage<R: Runtime>(
    app: AppHandle<R>,
    webview: Webview<R>,
    account: String,
    profile: String,
    space_id: Option<String>,
    every_space: Option<bool>,
) -> Result<UsageHistory, String> {
    // The renderer's scope is a stale-window guard, never authority to choose another owner.
    let scope = owner(webview.label())?;
    let every_space = every_space.unwrap_or(false);
    let expected = if every_space {
        scope.2.clone()
    } else {
        space_id.unwrap_or_default()
    };
    if scope != (account, profile, expected) {
        return Err("This window changed. Reopen usage.".into());
    }
    let (account, profile, space) = scope.clone();
    let store = store(&app);
    let result = tokio::task::spawn_blocking(move || {
        let db = store.connect().map_err(|e| e.to_string())?;
        let space = (!every_space).then_some(space.as_str());
        history(&db, &account, &profile, space, now_ms()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    if owner(webview.label())? != scope {
        return Err("This window changed. Reopen usage.".into());
    }
    Ok(result)
}

#[cfg(test)]
#[path = "run_usage_tests.rs"]
mod tests;
