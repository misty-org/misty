//! The workflows of the Automations page. They are kept on this computer and run in the background program, so the
//! ones with a schedule run with no window open.
//!
//! A workflow's graph runs in a JavaScript runtime with nothing around it (`js`). Its requests go through `web`, which
//! refuses this computer and its network, and the code people write runs in a second runtime of its own. Secrets and
//! accounts are sealed by whoever hosts this (`Outside`); the database only has their names.

// Everything here stays in the one folder it is given, which only Misty writes to.
#![allow(clippy::disallowed_methods)]

use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use base64::Engine as _;
use rusqlite::params;
use serde_json::{json, Value};
use tokio::sync::{oneshot, Semaphore};

mod data;
mod js;
mod pack;
mod runner;
mod store;
#[cfg(test)]
mod tests;
mod web;

use runner::{Active, Start};
use store::{new_id, now, parsed, text, Done, Store};

/// How many questions to agents go on at once.
const ASKING: usize = 4;
/// One message between the programs holds 2 MB.
const MOST_ANSWER: usize = 1_500_000;
pub(crate) const MOST_STEP: usize = 200_000;
const TICK: Duration = Duration::from_secs(10);

pub type Asked<'a> = Pin<Box<dyn Future<Output = Result<(String, String), String>> + Send + 'a>>;

/// What workflows need from the program they live in.
pub trait Outside: Send + Sync + 'static {
    /// Asks one of the person's agents, and answers with its words and its name.
    fn ask<'a>(&'a self, agent: &'a str, model: &'a str, rules: &'a str, text: String)
        -> Asked<'a>;
    /// The agents that can be asked, as `{id, name}`.
    fn agents(&self) -> Value;
    fn next_time(&self, cron: &str, timezone: &str, after: i64) -> Result<Option<i64>, String>;
    fn secret(&self, name: &str) -> Option<String>;
    fn set_secret(&self, name: &str, value: Option<&str>) -> Result<(), String>;
    /// Tells the open windows what happened.
    fn tell(&self, event: Value);
}

type Waiting = HashMap<(String, String), oneshot::Sender<Value>>;

pub(crate) struct Inner {
    pub(crate) store: Store,
    pub(crate) outside: Arc<dyn Outside>,
    pub(crate) runtime: tokio::runtime::Handle,
    pub(crate) asking: Semaphore,
    pub(crate) answers: Mutex<Waiting>,
    active: Mutex<HashMap<String, Active>>,
}

impl Inner {
    pub(crate) fn active(&self) -> MutexGuard<'_, HashMap<String, Active>> {
        self.active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn tell_changed(&self, what: &str) {
        self.outside
            .tell(json!({ "kind": "changed", "what": what }));
    }
}

#[derive(Clone)]
pub struct Workflows(Arc<Inner>);

impl Workflows {
    /// Opens the workflows kept in `folder`, takes up the runs that waited and starts keeping the schedules.
    /// Call it inside a tokio runtime.
    pub fn open(folder: &Path, outside: Arc<dyn Outside>) -> Result<Self, String> {
        let inner = Arc::new(Inner {
            store: Store::open(folder)?,
            outside,
            runtime: tokio::runtime::Handle::current(),
            asking: Semaphore::new(ASKING),
            answers: Mutex::default(),
            active: Mutex::default(),
        });
        inner.take_up()?;
        let kept = Arc::downgrade(&inner);
        tokio::spawn(async move {
            while let Some(inner) = kept.upgrade() {
                let _ = inner.run_due();
                drop(inner);
                tokio::time::sleep(TICK).await;
            }
        });
        Ok(Self(inner))
    }

    /// Answers one question of a window. `do` says which.
    pub async fn handle(&self, asked: Value) -> Result<Value, String> {
        let inner = self.0.clone();
        if asked["do"] == "ask" {
            let said = |key: &str| asked[key].as_str().unwrap_or_default();
            let _turn = inner.asking.acquire().await.map_err(text)?;
            let (answer, agent) = inner
                .outside
                .ask(
                    said("agent"),
                    said("model"),
                    said("rules"),
                    said("text").to_owned(),
                )
                .await?;
            return Ok(json!({ "text": answer, "agent": agent }));
        }
        tokio::task::spawn_blocking(move || inner.answer_window(&asked))
            .await
            .map_err(text)?
    }
}

impl Inner {
    fn run_due(self: &Arc<Self>) -> Done<()> {
        let due = self.store.rows(
            "SELECT workflow_id, block_id, cron, timezone FROM due WHERE next_at <= ?1",
            [now()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )?;
        for (id, block, cron, timezone) in due {
            // The next time is set first, so a run that can't start isn't tried again and again. Times that passed
            // while the computer was off are made up for once.
            match self.outside.next_time(&cron, &timezone, now()) {
                Ok(Some(next)) => self.store.run(
                    "UPDATE due SET next_at = ?3 WHERE workflow_id = ?1 AND block_id = ?2",
                    params![id, block, next],
                )?,
                _ => self.store.run(
                    "DELETE FROM due WHERE workflow_id = ?1 AND block_id = ?2",
                    params![id, block],
                )?,
            };
            let Some(version) = self.store.live(&id)? else {
                continue;
            };
            let _ = self.start(Start {
                workflow: self.live_body(&id, version)?,
                version: Some(version),
                trigger: "schedule",
                input: json!({}),
                from: Some(block),
                until: None,
                conversation: None,
                journal: Value::Null,
            });
            self.tell_changed("workflows");
        }
        Ok(())
    }

    fn live_body(&self, id: &str, version: i64) -> Done<Value> {
        let mut body = self.store.version(id, version)?;
        body["name"] = self.store.workflow(id)?["name"].clone();
        Ok(body)
    }

    /// Keeps the times of the version that is live.
    fn keep_times(&self, id: &str) -> Done<()> {
        self.store
            .run("DELETE FROM due WHERE workflow_id = ?1", [id])?;
        let Some(version) = self.store.live(id)? else {
            return Ok(());
        };
        let body = self.store.version(id, version)?;
        for (block, each) in body["blocks"].as_object().into_iter().flatten() {
            if each["type"] != "schedule" || each["enabled"] == false {
                continue;
            }
            let schedule = &each["values"]["schedule"];
            let (Some(cron), Some(timezone)) =
                (schedule["cron"].as_str(), schedule["timezone"].as_str())
            else {
                continue;
            };
            if let Some(next) = self.outside.next_time(cron, timezone, now())? {
                self.store.run(
                    "INSERT INTO due (workflow_id, block_id, cron, timezone, next_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![id, block, cron, timezone, next],
                )?;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_lines)]
    fn answer_window(self: &Arc<Self>, asked: &Value) -> Done<Value> {
        let store = &self.store;
        let said = |key: &str| -> Done<&str> {
            asked[key]
                .as_str()
                .ok_or_else(|| format!("It needs a {key}."))
        };
        let changed = |what: &str| {
            self.tell_changed(what);
            Ok(Value::Null)
        };
        match said("do")? {
            "overview" => store.overview(),
            "get" => store.workflow(said("id")?),
            "save" => {
                let saved = store.save(&asked["workflow"], asked["was"].as_i64())?;
                self.outside.tell(json!({
                    "kind": "saved", "id": saved["id"], "updatedAt": saved["updatedAt"], "by": asked["by"],
                }));
                Ok(json!({ "updatedAt": saved["updatedAt"], "createdAt": saved["createdAt"] }))
            }
            "delete" => {
                let id = said("id")?;
                let running: Vec<String> = store.rows(
                    "SELECT id FROM runs WHERE workflow_id = ?1 AND ended_at IS NULL",
                    [id],
                    |row| row.get(0),
                )?;
                for run in running {
                    self.cancel(&run)?;
                }
                store.run("DELETE FROM workflows WHERE id = ?1", [id])?;
                store.forget_runs()?;
                changed("workflows")
            }
            "place" => {
                store.place(
                    said("id")?,
                    asked["folder"].as_str(),
                    asked["position"].as_f64(),
                )?;
                changed("workflows")
            }
            "folder.save" => {
                let id = asked["id"].as_str().map_or_else(new_id, str::to_owned);
                store.run(
                    "INSERT INTO folders (id, name, position) VALUES (?1, ?2, ?3)
                     ON CONFLICT (id) DO UPDATE SET name = ?2",
                    params![id, said("name")?.trim(), now()],
                )?;
                self.tell_changed("workflows");
                Ok(json!({ "id": id }))
            }
            "folder.delete" => {
                // Its workflows stay, outside a folder.
                store.run("DELETE FROM folders WHERE id = ?1", [said("id")?])?;
                changed("workflows")
            }

            "versions" => store.versions(said("id")?),
            "version.get" => {
                store.version(said("id")?, asked["number"].as_i64().unwrap_or_default())
            }
            "version.name" => {
                store.run(
                    "UPDATE versions SET name = ?3 WHERE workflow_id = ?1 AND number = ?2",
                    params![said("id")?, asked["number"].as_i64(), said("name")?.trim()],
                )?;
                changed("workflows")
            }
            "deploy" => {
                let id = said("id")?;
                let number = match asked["number"].as_i64() {
                    Some(number) => {
                        store.version(id, number)?;
                        number
                    }
                    None => store.add_version(id, &store.workflow(id)?)?,
                };
                store.run(
                    "UPDATE workflows SET live = ?2 WHERE id = ?1",
                    params![id, number],
                )?;
                if let Err(why) = self.keep_times(id) {
                    store.run("UPDATE workflows SET live = NULL WHERE id = ?1", [id])?;
                    store.run("DELETE FROM due WHERE workflow_id = ?1", [id])?;
                    self.tell_changed("workflows");
                    return Err(why);
                }
                self.tell_changed("workflows");
                Ok(json!({ "number": number }))
            }
            "undeploy" => {
                let id = said("id")?;
                store.run("UPDATE workflows SET live = NULL WHERE id = ?1", [id])?;
                self.keep_times(id)?;
                changed("workflows")
            }
            "next" => {
                let next = self
                    .outside
                    .next_time(said("cron")?, said("timezone")?, now())?;
                Ok(json!({ "at": next }))
            }

            "run" => self.run_asked(asked),
            "cancel" => self.cancel(said("run")?).map(|()| Value::Null),
            "answer" => self
                .answer(said("run")?, said("key")?, asked["answer"].clone())
                .map(|()| Value::Null),
            "runs" => store.runs(asked),
            "run.get" => store
                .run_details(said("run")?)
                .map(|run| fit(run, MOST_ANSWER)),

            "agents" => Ok(self.outside.agents()),
            "services" => Ok(json!({ "json": pack::list() })),
            "service" => pack::form(said("type")?)
                .map(|form| json!({ "json": form }))
                .ok_or_else(|| "Misty doesn't have that service.".into()),

            "secrets" => {
                let names = store.rows("SELECT name FROM secrets ORDER BY name", [], |row| {
                    row.get::<_, String>(0)
                })?;
                Ok(json!(names))
            }
            "secret.set" => {
                let name = said("name")?.trim();
                let fits = |char: char| char.is_ascii_alphanumeric() || char == '_';
                if name.is_empty()
                    || !name.chars().all(fits)
                    || name.starts_with(|char: char| char.is_ascii_digit())
                {
                    return Err("A name has only letters, numbers and _.".into());
                }
                self.outside
                    .set_secret(&format!("secret:{name}"), Some(said("value")?))?;
                store.run(
                    "INSERT OR IGNORE INTO secrets (name, created_at) VALUES (?1, ?2)",
                    params![name, now()],
                )?;
                changed("secrets")
            }
            "secret.delete" => {
                let name = said("name")?;
                self.outside.set_secret(&format!("secret:{name}"), None)?;
                store.run("DELETE FROM secrets WHERE name = ?1", [name])?;
                changed("secrets")
            }
            "accounts" => {
                let rows = store.rows(
                    "SELECT id, service, name FROM accounts ORDER BY name",
                    [],
                    |row| {
                        Ok(json!({
                            "id": row.get::<_, String>(0)?,
                            "service": row.get::<_, String>(1)?,
                            "name": row.get::<_, String>(2)?,
                        }))
                    },
                )?;
                Ok(json!(rows))
            }
            "account.save" => self.save_account(asked),
            "account.delete" => {
                let id = said("id")?;
                self.outside.set_secret(&format!("account:{id}"), None)?;
                store.run("DELETE FROM accounts WHERE id = ?1", [id])?;
                changed("accounts")
            }

            "tables" => Ok(json!(store.tables()?)),
            "table.save" => {
                let saved = store.save_table(asked)?;
                self.tell_changed("table");
                Ok(saved)
            }
            "table.remove" => {
                store.run("DELETE FROM tables WHERE id = ?1", [said("id")?])?;
                changed("table")
            }
            "table.rows" => store.table_page(said("table")?, asked["from"].as_i64().unwrap_or(0)),
            "table.add" => {
                let mut rows = Vec::new();
                for row in asked["rows"].as_array().into_iter().flatten() {
                    rows.push(store.add_row(said("table")?, row)?);
                }
                self.tell_changed("table");
                Ok(json!(rows))
            }
            "table.set" => {
                let row = store.set_row(said("table")?, said("row")?, &asked["data"])?;
                self.tell_changed("table");
                Ok(row)
            }
            "table.drop" => {
                for row in asked["rows"].as_array().into_iter().flatten() {
                    store.run(
                        "DELETE FROM table_rows WHERE id = ?1",
                        params![row.as_str()],
                    )?;
                }
                changed("table")
            }

            "bases" => Ok(json!(store.bases()?)),
            "base.save" => {
                let saved = store.save_base(asked)?;
                self.tell_changed("knowledge");
                Ok(saved)
            }
            "base.delete" => {
                store.delete_base(said("id")?)?;
                changed("knowledge")
            }
            "documents" => Ok(json!(store.documents(said("base")?)?)),
            "document" => store.document(said("id")?),
            "document.add" => {
                let id = store.add_document(said("base")?, said("name")?, said("content")?)?;
                self.tell_changed("knowledge");
                Ok(json!({ "id": id }))
            }
            "document.delete" => {
                store.delete_document(said("id")?)?;
                changed("knowledge")
            }
            "knowledge.search" => store.search(asked),

            "files" => Ok(json!(store.files()?)),
            "file.get" => store
                .read_file(said("id")?)
                .map(|file| fit(file, MOST_ANSWER)),
            "file.add" => {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(said("base64")?)
                    .map_err(text)?;
                // A large file comes in parts, each of them after the first with `more`.
                let made = store.add_file(said("name")?, &bytes, asked["more"] == true)?;
                self.tell_changed("file");
                Ok(made)
            }
            "file.rename" => {
                store.rename_file(said("id")?, said("name")?)?;
                changed("file")
            }
            "file.delete" => {
                store.delete_file(said("id")?)?;
                changed("file")
            }
            _ => Err("Misty's background program is an older version. Restart Misty.".into()),
        }
    }

    fn run_asked(self: &Arc<Self>, asked: &Value) -> Done<Value> {
        let id = asked["id"].as_str().ok_or("It needs an id.")?;
        let version = if asked["live"] == true {
            Some(self.store.live(id)?.ok_or("It isn't live yet.")?)
        } else {
            None
        };
        let workflow = match version {
            Some(version) => self.live_body(id, version)?,
            None => self.store.workflow(id)?,
        };
        // To run from one block, everything else keeps what it answered in an earlier run.
        let mut journal = Value::Null;
        if let (Some(from), Some(run)) = (asked["again"].as_str(), asked["run"].as_str()) {
            journal = self.store.journal(run)?;
            let after = blocks_after(&workflow, from);
            if let Some(kept) = journal.as_object_mut() {
                kept.retain(|key, _| {
                    let mut parts = key
                        .split(['/', ':'])
                        .map(|part| part.split_once('.').map_or(part, |(block, _)| block));
                    !parts.any(|block| after.iter().any(|each| each == block))
                });
            }
        }
        let owned = |key: &str| asked[key].as_str().map(str::to_owned);
        let input = match &asked["input"] {
            Value::Object(_) => asked["input"].clone(),
            _ => json!({}),
        };
        self.start(Start {
            workflow,
            version,
            trigger: runner::trigger_name(asked["trigger"].as_str().unwrap_or("manual")),
            input,
            from: owned("from"),
            until: owned("until"),
            conversation: owned("conversation"),
            journal,
        })
    }

    fn save_account(&self, asked: &Value) -> Done<Value> {
        let id = asked["id"].as_str().map_or_else(new_id, str::to_owned);
        let service = asked["service"].as_str().ok_or("It needs a service.")?;
        let name = asked["name"].as_str().unwrap_or_default().trim();
        let slot = format!("account:{id}");
        // A field left empty keeps what it had.
        let mut values = self
            .outside
            .secret(&slot)
            .map(|kept| parsed(&kept)["values"].clone())
            .and_then(|kept| kept.as_object().cloned())
            .unwrap_or_default();
        for (field, value) in asked["values"].as_object().into_iter().flatten() {
            if value.as_str().is_some_and(|value| !value.trim().is_empty()) {
                values.insert(field.clone(), value.clone());
            }
        }
        let kept = json!({ "values": values, "secret": asked["secret"] });
        self.outside.set_secret(&slot, Some(&kept.to_string()))?;
        self.store.run(
            "INSERT INTO accounts (id, service, name, created_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (id) DO UPDATE SET name = ?3",
            params![id, service, name, now()],
        )?;
        self.tell_changed("accounts");
        Ok(json!({ "id": id }))
    }
}

/// Shortens the longest values of an answer that is too large for one message.
pub(crate) fn fit(value: Value, most: usize) -> Value {
    if value.to_string().len() <= most {
        return value;
    }
    let mut keep = 40_000;
    let mut short = value.clone();
    while short.to_string().len() > most && keep > 100 {
        short = shorten(&value, keep);
        keep /= 4;
    }
    short
}

fn shorten(value: &Value, keep: usize) -> Value {
    match value {
        Value::String(text) if text.len() > keep => {
            let start: String = text.chars().take(keep).collect();
            json!(format!(
                "{start}… ({} characters in all)",
                text.chars().count()
            ))
        }
        Value::Array(items) => {
            let mut short: Vec<Value> = items
                .iter()
                .take(keep / 20 + 5)
                .map(|item| shorten(item, keep))
                .collect();
            if items.len() > short.len() {
                short.push(json!(format!("… ({} items in all)", items.len())));
            }
            Value::Array(short)
        }
        Value::Object(fields) => fields
            .iter()
            .map(|(name, field)| (name.clone(), shorten(field, keep)))
            .collect(),
        other => other.clone(),
    }
}

/// A block, everything its lines lead to, and the loops around them.
fn blocks_after(workflow: &Value, from: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut visit = vec![from.to_owned()];
    while let Some(id) = visit.pop() {
        if found.contains(&id) {
            continue;
        }
        for edge in workflow["edges"].as_array().into_iter().flatten() {
            if edge["source"] == id.as_str() {
                visit.extend(edge["target"].as_str().map(str::to_owned));
            }
        }
        visit.extend(
            workflow["blocks"][&id]["parentId"]
                .as_str()
                .map(str::to_owned),
        );
        found.push(id);
    }
    found
}
