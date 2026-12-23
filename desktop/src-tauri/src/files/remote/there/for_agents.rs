//! The files tools with a computer named: an agent here asking for files on another of its owner's
//! computers. The request says which agent it is for, and that computer allows only the folders the
//! person lent the agent there. What it lacks is asked about once, here, and the yes is kept there.
//! This computer's own end of a copy passes the same checks as every other files tool.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use ::files::Access;
use futures_util::{future::BoxFuture, FutureExt};
use jobs::Outcome;
use serde_json::{json, Value};

use super::super::{
    agents::{lacking, Admits},
    changes::mark_of,
    work::{self, Whose},
};
use super::{
    ask::{computers, merge, pieces, signed_in, Ask, AskError, Computer},
    between::{landing, BetweenJob, Carried, End},
    paths::{joined, name_of, parent_of},
};
use crate::agents::file_grants;
use crate::files::{
    agent_access::Device,
    agent_ask::{for_folder, ready_for, Elsewhere, Want},
    agent_authorize::{self as authorize, AgentCaller, Entry},
    agent_paths::{
        admit, admit_whole,
        tools::{failure, optional, path_list, text},
    },
    agent_trash::move_to_trash_for_agent,
    blocking,
    transfer::{Resolution, TransferOp},
};
use crate::server_api::Server;

const LISTED_MOST: usize = 500;
const HEAD_MOST: u64 = 256 * 1024;
const HEAD_DEFAULT: u64 = 64 * 1024;
/// Folders one call may ask the person about.
const FOLDERS_MOST: usize = 5;

/// Runs a call that names another computer. None leaves it to this computer's own tools.
pub(crate) async fn call(
    caller: &AgentCaller,
    name: &str,
    input: &Value,
) -> Option<Result<Value, String>> {
    if name == "files.places" {
        return Some(places(caller, input).await);
    }
    let (from, to) = (optional(input, "computer"), optional(input, "to_computer"));
    if from.is_none() && to.is_none() {
        return None;
    }
    match ends(from, to).await {
        Ok((_, None, None)) => None,
        Ok((server, from, to)) => Some(elsewhere(caller, server, name, input, from, to).await),
        Err(error) => Some(Err(error)),
    }
}

type Ends = (Server, Option<Computer>, Option<Computer>);

/// Where the items are and where they go. A copy goes to the computer its items are on, unless the
/// call names another.
async fn ends(from: Option<&str>, to: Option<&str>) -> Result<Ends, String> {
    let server = signed_in()?;
    let list = computers(&server).await?;
    let own = crate::server_api::device();
    let find = |text: &str| which(&list, own.as_ref(), text);
    let from = from.map(find).transpose()?.flatten();
    let to = match to {
        Some(to) => find(to)?,
        None => from.clone(),
    };
    Ok((server, from, to))
}

/// The computer a tool names. None is this one.
pub(super) fn which(
    list: &[Computer],
    own: Option<&(String, String)>,
    text: &str,
) -> Result<Option<Computer>, String> {
    let same = |name: &str| name.trim().to_lowercase() == text.to_lowercase();
    if same("this") || same("this computer") || own.is_some_and(|(id, _)| id == text) {
        return Ok(None);
    }
    let own_id = own.map(|(id, _)| id.as_str());
    if let Some(found) = list.iter().find(|computer| computer.id == text) {
        return Ok(Some(found.clone()));
    }
    let found: Vec<&Computer> = list
        .iter()
        .filter(|computer| same(&computer.name))
        .collect();
    let is_own = |computer: &Computer| Some(computer.id.as_str()) == own_id;
    match found.as_slice() {
        [one] => Ok((!is_own(one)).then(|| (*one).clone())),
        [] if own.is_some_and(|(_, name)| same(name)) => Ok(None),
        [] => Err(format!(
            "The person has no computer called {text}. files.places lists them."
        )),
        _ => Err(format!(
            "More than one computer is called {text}. Use the id that files.places gives."
        )),
    }
}

async fn elsewhere(
    caller: &AgentCaller,
    server: Server,
    name: &str,
    input: &Value,
    from: Option<Computer>,
    to: Option<Computer>,
) -> Result<Value, String> {
    if matches!(name, "files.copy" | "files.move") {
        return Copying {
            caller,
            server,
            from,
            to,
            moves: name == "files.move",
        }
        .run(input)
        .await;
    }
    let Some(computer) = from else {
        return Err("Only files.copy and files.move take to_computer.".to_owned());
    };
    let there = There::new(caller, server, computer);
    let mut answer = there.tool(name, input).await?;
    answer["computer"] = json!(there.computer.name);
    Ok(answer)
}

/// One other computer, asked for one agent.
struct There<'a> {
    caller: &'a AgentCaller,
    ask: Ask,
    computer: Computer,
}

impl<'a> There<'a> {
    fn new(caller: &'a AgentCaller, server: Server, computer: Computer) -> Self {
        Self {
            caller,
            ask: Ask::agent(server, &computer.id, Some(&caller.agent)),
            computer,
        }
    }

    async fn tool(&self, name: &str, input: &Value) -> Result<Value, String> {
        match name {
            "files.list" => self.list(input).await,
            "files.search" => {
                let folder = text(input, "folder")?;
                let limit = input["limit"].as_u64().unwrap_or(100).clamp(1, 100);
                let args =
                    json!({ "query": text(input, "query")?, "path": folder, "limit": limit });
                let found = self.done("files.find", args, folder).await?;
                Ok(json!({ "folder": folder, "items": found["items"], "state": found["state"] }))
            }
            "files.info" => {
                let path = text(input, "path")?;
                self.done("files.info", json!({ "path": path }), path).await
            }
            "files.stat" => {
                let path = text(input, "path")?;
                let info = self
                    .done("files.info", json!({ "path": path }), path)
                    .await?;
                let entry = &info["entry"];
                Ok(json!({
                    "path": path, "kind": entry["kind"], "size": entry["size"],
                    "modifiedMs": entry["modifiedMs"],
                }))
            }
            "files.read" => self.read(input).await,
            "files.create_folder" => {
                let path = text(input, "path")?;
                let folder = parent_of(path).ok_or("Say the new folder's full path.")?;
                let args = json!({ "dir": folder, "name": name_of(path) });
                let created = self.done("files.create_folder", args, path).await?;
                Ok(json!({ "created": created }))
            }
            "files.rename" => {
                let path = text(input, "path")?;
                let args = json!({ "path": path, "name": text(input, "name")? });
                let entry = self.done("files.rename", args, path).await?;
                Ok(json!({ "renamed": { "from": path, "to": entry["path"] } }))
            }
            "files.trash" => {
                let paths = path_list(input, "paths")?;
                let (trashed, failed) = self.trash(&paths).await?;
                Ok(json!({
                    "trashed": trashed, "failed": failed,
                    "note": "They went to that computer's system Trash, where the person puts back or deletes them. Nothing was deleted.",
                }))
            }
            _ => Err(format!(
                "{name} works only on this computer. Copy what you need here with files.copy \
first. Nothing was done."
            )),
        }
    }

    async fn list(&self, input: &Value) -> Result<Value, String> {
        let path = text(input, "path")?;
        let hidden = input["hidden"].as_bool() == Some(true);
        let args = json!({ "path": path, "hidden": hidden });
        let mut listing = self.done("files.list", args, path).await?;
        let mut more = listing["truncated"] == true;
        let mut entries = listing["entries"]
            .as_array_mut()
            .map(std::mem::take)
            .unwrap_or_default();
        entries.sort_by_key(|entry| {
            (
                entry["kind"] != "folder",
                entry["name"].as_str().unwrap_or_default().to_lowercase(),
            )
        });
        if entries.len() > LISTED_MOST {
            entries.truncate(LISTED_MOST);
            more = true;
        }
        Ok(json!({ "path": path, "entries": entries, "more": more }))
    }

    /// Only a text's beginning crosses this way. All of a file is copied here first.
    async fn read(&self, input: &Value) -> Result<Value, String> {
        let path = text(input, "path")?;
        let whole = "Copy it here with files.copy, and read the copy.";
        let past = |key: &str, first: u64| input[key].as_u64().is_some_and(|at| at > first);
        if past("offset", 0) || past("startLine", 1) {
            return Err(format!(
                "From another computer only the beginning of a file can be read. {whole}"
            ));
        }
        let limit = input["maxBytes"]
            .as_u64()
            .or(input["length"].as_u64())
            .unwrap_or(HEAD_DEFAULT)
            .clamp(1, HEAD_MOST);
        let args = json!({ "path": path, "limit": limit });
        let head = self.done("files.read_head", args, path).await?;
        if head["binary"] == true {
            return Err(format!("{} isn't a text. {whole}", name_of(path)));
        }
        let cut = head["truncated"] == true;
        Ok(json!({
            "path": path, "text": head["text"], "encoding": "utf8", "eof": !cut, "truncated": cut,
        }))
    }

    /// What went to that computer's Trash, by its old path, and what didn't.
    async fn trash(&self, paths: &[String]) -> Result<(Vec<Value>, Vec<Value>), String> {
        let args = json!({ "paths": paths });
        let (answer, error) = self.asked("files.trash", args).await;
        let list = |key: &str| answer[key].as_array().into_iter().flatten();
        let gone: Vec<&str> = list("trashed")
            .filter_map(|item| item["originalPath"].as_str())
            .collect();
        let said: HashMap<&str, &str> = list("failed")
            .filter_map(|item| Some((item["path"].as_str()?, item["error"].as_str()?)))
            .collect();
        let rest = error.map_or_else(
            || "It couldn't be moved to the Trash.".to_owned(),
            |error| error.message,
        );
        let mut failed = Vec::new();
        for path in paths {
            let stayed = !gone.contains(&path.as_str());
            let why = stayed.then(|| said.get(path.as_str()).copied().unwrap_or(&rest));
            self.note("files.trash", path, why).await?;
            failed.extend(why.map(|why| failure(path, why)));
        }
        if gone.is_empty() {
            let why = said.values().next().map(|why| (*why).to_owned());
            return Err(why.unwrap_or(rest));
        }
        let trashed = gone
            .iter()
            .map(|path| json!({ "path": path, "to": "the system Trash" }))
            .collect();
        Ok((trashed, failed))
    }

    /// Puts the original of a copy in that computer's Trash, while it is still what `mark` says.
    async fn trash_original(&self, path: &str, mark: Option<&String>) -> Result<(), String> {
        let args = json!({ "paths": [path], "mark": mark });
        let (answer, error) = self.asked("files.trash", args).await;
        let error = match (answer["failed"][0]["error"].as_str(), error) {
            (Some(why), _) => Some(stayed(why)),
            (None, Some(error)) if error.unsure() => Some(format!(
                "It was copied, but it isn't known whether the original went to the Trash. {}",
                error.message
            )),
            (None, error) => error.map(|error| stayed(&error.message)),
        };
        self.note("files.trash", path, error.as_deref()).await?;
        error.map_or(Ok(()), Err)
    }

    /// Asks for one thing about one path, and writes down what came of it.
    async fn done(&self, op: &str, args: Value, path: &str) -> Result<Value, String> {
        let (answer, error) = self.asked(op, args).await;
        let error = error.map(|error| error.message);
        self.note(&self.caller.op, path, error.as_deref()).await?;
        error.map_or(Ok(answer), Err)
    }

    /// Asks, and where the agent lacks a folder there, asks the person and then the computer again.
    async fn asked(&self, op: &str, mut args: Value) -> (Value, Option<AskError>) {
        args["agent"] = json!(self.caller.agent);
        let Some(pieces) = pieces(op, args) else {
            let long = "That name or path is too long to send to another computer.";
            return (Value::Null, Some(AskError::new("too_large", long)));
        };
        let (mut all, mut lent) = (Value::Null, Vec::new());
        for piece in pieces {
            loop {
                let error = match self.ask.call(op, piece.clone()).await {
                    Ok(answer) => {
                        merge(&mut all, answer);
                        break;
                    }
                    Err(error) => error,
                };
                match lacking(&error.message) {
                    Some(folder)
                        if error.code == "agent_not_allowed" && lent.len() < FOLDERS_MOST =>
                    {
                        if let Err(refused) = self.lend(&mut lent, folder, &error.message).await {
                            return (all, Some(AskError::new("failed", refused)));
                        }
                    }
                    _ => return (all, Some(error)),
                }
            }
        }
        (all, None)
    }

    /// The person's answer, kept on that computer. The same folder is never asked about twice in a
    /// call, whatever that computer says to the yes.
    async fn lend(
        &self,
        lent: &mut Vec<(PathBuf, Access)>,
        lacks: (PathBuf, Access),
        refused: &str,
    ) -> Result<(), String> {
        if lent.contains(&lacks) {
            return Err(refused.to_owned());
        }
        let device = Device {
            id: self.computer.id.clone(),
            name: self.computer.name.clone(),
        };
        // The yes is on that computer before this returns (`keep_there`).
        for_folder(self.caller, Some(device), &lacks.0, lacks.1).await?;
        lent.push(lacks);
        Ok(())
    }

    async fn note(&self, op: &str, path: &str, error: Option<&str>) -> Result<(), String> {
        let caller = self.caller.clone();
        let path = PathBuf::from(format!("{}: {path}", self.computer.name));
        let (op, error) = (op.to_owned(), error.map(str::to_owned));
        blocking(move || {
            authorize::record(
                &caller,
                &Entry {
                    grant: None,
                    op: &op,
                    path: &path,
                    result: if error.is_none() { "ok" } else { "denied" },
                    reason: error.as_deref(),
                    content_hash: None,
                    replaced: None,
                    bytes: None,
                },
            )
        })
        .await
    }
}

/// Tells another computer that the person here lets an agent use a folder there. Only that computer
/// keeps the yes, and it does so only for a device the person allowed there.
async fn lend_there(
    server: &Server,
    device: &str,
    agent: &str,
    folder: &Path,
    change: bool,
) -> Result<(), String> {
    let args = json!({ "agent": agent, "root": folder, "change": change });
    Ask::person(server.clone(), device)
        .call("files.allow_agent", args)
        .await?;
    Ok(())
}

/// How a yes the person gave here reaches the computer that has the folder (`agent_ask.rs`).
pub(crate) fn keep_there(kept: Elsewhere) -> BoxFuture<'static, Result<(), String>> {
    async move {
        let server = signed_in()?;
        if crate::server_api::account().as_deref() != Some(kept.account.as_str()) {
            return Err("Reopen the original account before continuing.".to_owned());
        }
        lend_there(
            &server,
            &kept.computer.id,
            &kept.agent,
            &kept.folder,
            kept.change,
        )
        .await
    }
    .boxed()
}

struct Copying<'a> {
    caller: &'a AgentCaller,
    server: Server,
    from: Option<Computer>,
    to: Option<Computer>,
    moves: bool,
}

/// What came of a copy, by the paths of the originals.
#[derive(Default)]
struct Copied {
    done: Vec<String>,
    /// What those were when their copies began, when the originals go afterwards.
    marks: HashMap<String, String>,
    created: Vec<String>,
    failed: Vec<Value>,
}

fn stayed(why: &str) -> String {
    format!("It was copied, but the original stayed where it was. {why}")
}

impl Copying<'_> {
    /// The originals go to the Trash after they were copied to another computer.
    fn leaves(&self) -> bool {
        self.moves && !self.one_computer()
    }

    fn there(&self, computer: &Computer) -> There<'_> {
        There::new(self.caller, self.server.clone(), computer.clone())
    }

    fn one_computer(&self) -> bool {
        self.from.as_ref().map(|end| &end.id) == self.to.as_ref().map(|end| &end.id)
    }

    async fn run(&self, input: &Value) -> Result<Value, String> {
        let paths = path_list(input, "paths")?;
        let dir = text(input, "to")?;
        let since = self.check_here(&paths, dir).await?;
        let mut copied = self.copy(&paths, dir, since).await?;
        if self.leaves() {
            let kept = self.clear(&copied).await;
            copied.failed.extend(kept);
        }
        if copied.done.is_empty() {
            let reasons: Vec<&str> = copied
                .failed
                .iter()
                .filter_map(|failure| failure["error"].as_str())
                .collect();
            return Err(reasons.join(" "));
        }
        let name = |end: &Option<Computer>| {
            end.as_ref()
                .map_or("this computer", |computer| computer.name.as_str())
                .to_owned()
        };
        let mut answer = json!({
            "from": name(&self.from), "to": name(&self.to), "created": copied.created,
            "failed": copied.failed,
        });
        answer[if self.moves { "moved" } else { "copied" }] = json!(copied.done);
        Ok(answer)
    }

    /// This computer's end passes the same questions and checks as every other files tool. How many
    /// yeses had been taken back by then (`work::now`).
    async fn check_here(&self, paths: &[String], dir: &str) -> Result<u64, String> {
        let mut wants = Vec::new();
        let mut want = |path: &str, access: Access, whole: bool| {
            wants.push(Want {
                path: PathBuf::from(path),
                access,
                whole,
            });
        };
        if self.from.is_none() {
            let access = if self.moves {
                Access::Write
            } else {
                Access::Read
            };
            for path in paths {
                want(path, access, true);
            }
        }
        if self.to.is_none() {
            want(dir, Access::Write, false);
            for path in paths {
                want(&landing(dir, path), Access::Write, false);
            }
        }
        ready_for(self.caller, wants.clone()).await?;
        let since = work::now();
        let caller = self.caller.clone();
        blocking(move || {
            authorize::within(caller, || {
                for want in &wants {
                    let check = if want.whole { admit_whole } else { admit };
                    check(&want.path.to_string_lossy(), want.access)?;
                }
                Ok(since)
            })
        })
        .await
    }

    /// Asked again of what was really opened, since another folder may have taken its place by then.
    fn admits(&self) -> Admits {
        let caller = self.caller.clone();
        Arc::new(move |path, access| {
            let path = path.to_string_lossy();
            authorize::within(caller.clone(), || match access {
                Access::Read => admit_whole(&path, access),
                Access::Write => admit(&path, access),
            })
            .map(drop)
        })
    }

    /// The places on this computer that a copy reads or changes.
    fn places_here(&self, sources: &[String], dir: &str) -> Vec<PathBuf> {
        let from = sources.iter().filter(|_| self.from.is_none());
        let to = sources.iter().filter(|_| self.to.is_none());
        from.map(PathBuf::from)
            .chain(to.map(|source| PathBuf::from(landing(dir, source))))
            .collect()
    }

    /// Between two computers it is always a copy, and the originals go only after it is whole.
    fn job(&self, sources: &[String], dir: &str) -> BetweenJob {
        let end = |computer: &Option<Computer>| {
            computer.as_ref().map(|computer| End {
                device: computer.id.clone(),
                name: computer.name.clone(),
            })
        };
        BetweenJob {
            op: if self.moves && self.one_computer() {
                TransferOp::Move
            } else {
                TransferOp::Copy
            },
            window: None,
            from: end(&self.from),
            to: end(&self.to),
            sources: sources.to_vec(),
            dir: dir.to_owned(),
            answers: sources
                .iter()
                .map(|source| (source.clone(), Resolution::Skip))
                .collect(),
            agent: Some(self.caller.agent.clone()),
            leaves: self.leaves(),
            admits: Some(self.admits()),
            server: Some(self.server.clone()),
        }
    }

    async fn copy(&self, paths: &[String], dir: &str, since: u64) -> Result<Copied, String> {
        let mut copied = Copied::default();
        let mut left = paths.to_vec();
        let mut lent = Vec::new();
        while !left.is_empty() {
            let whose = Whose {
                device: None,
                agent: Some(self.caller.agent.clone()),
                places: self.places_here(&left, dir),
                since: Some(since),
            };
            let carried = carried(whose, self.job(&left, dir)).await?;
            left.retain(|path| !carried.done.contains(path));
            copied.done.extend(carried.done);
            copied.marks.extend(carried.marks);
            copied.created.extend(carried.result.created);
            let mut lacks = None;
            for failed in carried.result.failed {
                match lacking(&failed.error).filter(|folder| !lent.contains(folder)) {
                    Some(folder) => lacks = lacks.or(Some((folder, failed.error))),
                    None => {
                        left.retain(|path| *path != failed.path);
                        copied.failed.push(failure(&failed.path, failed.error));
                    }
                }
            }
            let Some((folder, refused)) = lacks else {
                break;
            };
            // What is copied is read there, and where it goes is changed.
            let end = if self.one_computer() || folder.1 == Access::Read {
                &self.from
            } else {
                &self.to
            };
            let Some(computer) = end else { break };
            let there = self.there(computer);
            let answer = if lent.len() < FOLDERS_MOST {
                there.lend(&mut lent, folder, &refused).await
            } else {
                Err(refused)
            };
            if let Err(error) = answer {
                let failures = left.drain(..).map(|path| failure(&path, &error));
                copied.failed.extend(failures);
            }
        }
        for path in left {
            copied.failed.push(failure(
                &path,
                format!(
                    "An item named {} is in that folder already. Rename one first.",
                    name_of(&path)
                ),
            ));
        }
        self.note(&copied, dir).await?;
        Ok(copied)
    }

    async fn note(&self, copied: &Copied, dir: &str) -> Result<(), String> {
        for (end, to) in [(&self.from, false), (&self.to, true)] {
            let Some(computer) = end else { continue };
            let there = self.there(computer);
            let at = |path: &str| {
                if to {
                    joined(dir, name_of(path))
                } else {
                    path.to_owned()
                }
            };
            for path in &copied.done {
                there.note(&self.caller.op, &at(path), None).await?;
            }
            for failed in &copied.failed {
                let path = at(failed["path"].as_str().unwrap_or_default());
                let error = failed["error"].as_str();
                there.note(&self.caller.op, &path, error).await?;
            }
        }
        Ok(())
    }

    /// Puts the originals in the Trash, now that their copies are whole. What changed since its copy
    /// began stays. What stayed, and why.
    async fn clear(&self, copied: &Copied) -> Vec<Value> {
        let mut kept = Vec::new();
        for path in &copied.done {
            let mark = copied.marks.get(path);
            let gone = match &self.from {
                Some(computer) => self.there(computer).trash_original(path, mark).await,
                None => self.trash_here(path, mark).await,
            };
            if let Err(error) = gone {
                kept.push(failure(path, &error));
            }
        }
        kept
    }

    async fn trash_here(&self, path: &str, mark: Option<&String>) -> Result<(), String> {
        let (caller, asked, mark) = (self.caller.clone(), path.to_owned(), mark.cloned());
        blocking(move || {
            let path = authorize::within(caller, || {
                let path = admit_whole(&asked, Access::Write)?;
                authorize::instructions_inside(&path, None)?;
                Ok::<_, String>(path)
            })?;
            if mark.is_none() || mark_of(&path) != mark {
                return Err("It changed since, or Misty can't tell whether it did.".to_owned());
            }
            move_to_trash_for_agent(crate::files::app()?, &path).map(drop)
        })
        .await
        .map_err(|error| stayed(&error))
    }
}

async fn carried(whose: Whose, job: BetweenJob) -> Result<Carried, String> {
    let queue = crate::background::jobs()?;
    let id = work::begin(whose, vec![job])?
        .into_iter()
        .next()
        .ok_or("It couldn't be started.")?;
    match queue.wait(id).await {
        Outcome::Completed(value) => {
            serde_json::from_value(value).map_err(|error| error.to_string())
        }
        Outcome::Cancelled => Err("The person stopped it. What was copied so far stays.".into()),
        Outcome::Failed(reason) => Err(reason),
    }
}

/// The folders an agent has here and the person's other computers, or its folders on one of those.
async fn places(caller: &AgentCaller, input: &Value) -> Result<Value, String> {
    if let Some(name) = optional(input, "computer") {
        let (server, computer, _) = ends(Some(name), None).await?;
        if let Some(computer) = computer {
            let there = There::new(caller, server, computer);
            let hello = there.done("files.hello", json!({}), "its places").await?;
            return Ok(json!({
                "computer": there.computer.name, "id": there.computer.id,
                "platform": hello["platform"], "home": hello["home"], "folders": hello["places"],
            }));
        }
    }
    let agent = caller.agent.clone();
    let folders = blocking(move || {
        let grants = file_grants::live_for(crate::files::app()?, &agent)?;
        Ok(grants
            .iter()
            .map(|grant| json!({ "path": grant.root, "change": grant.caps.writes() }))
            .collect::<Vec<Value>>())
    })
    .await?;
    let own = crate::server_api::device();
    let mut answer = json!({
        "computer": own.as_ref().map(|(_, name)| name), "id": own.as_ref().map(|(id, _)| id),
        "home": dirs::home_dir(), "folders": folders, "computers": [],
    });
    let listed = match signed_in() {
        Ok(server) => computers(&server).await,
        Err(error) => Err(error),
    };
    match listed {
        Ok(list) => {
            let others = list
                .iter()
                .filter(|computer| Some(&computer.id) != own.as_ref().map(|(id, _)| id));
            answer["computers"] = others
                .map(|computer| {
                    json!({
                        "id": computer.id, "name": computer.name, "platform": computer.platform,
                        "online": computer.online, "remoteControl": computer.remote_control,
                    })
                })
                .collect();
        }
        Err(error) => answer["note"] = json!(error),
    }
    Ok(answer)
}
