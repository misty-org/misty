//! An agent on another computer that asks for files here. The request names it, and only this
//! computer's own answers count: every path has to be inside a folder lent to that agent here, with
//! the right to change it where it would change. What stays closed to agents here stays closed.
//! The answers are the same ones agents on this computer go by (`agent_reach.rs`), so a no counts for
//! an agent on another computer too. A folder nobody answered for yet is named in the refusal, so
//! that the other computer can ask the person about exactly that one.
use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use ::files::{
    disk::{
        fs_files,
        walk::{walk, WalkFor},
        WalkFlow,
    },
    secrets::closed_to_agents,
    Access,
};
use serde_json::Value;
use storage::store::Store;

use super::Refusal;
use crate::agents::file_grants::{self, Grant};
use crate::files::{
    agent_access,
    agent_ask::may_be_asked,
    agent_authorize::{closed_text, holds_closed_text, protected},
    agent_reach::{Reach, Standing},
    asked_path, files_gate,
};

const LONGEST_LOOK: Duration = Duration::from_secs(20);

const LACKS_READ: &str = "The person hasn't let this agent read this folder yet: ";
const LACKS_CHANGE: &str = "The person hasn't let this agent change this folder yet: ";

fn lacks(folder: &Path, access: Access) -> String {
    let words = match access {
        Access::Read => LACKS_READ,
        Access::Write => LACKS_CHANGE,
    };
    format!("{words}{}", folder.display())
}

/// The folder such a refusal is about, by its real path on the computer that said it.
pub(super) fn lacking(message: &str) -> Option<(PathBuf, Access)> {
    [(LACKS_READ, Access::Read), (LACKS_CHANGE, Access::Write)]
        .into_iter()
        .find_map(|(words, access)| {
            let (_, folder) = message.split_once(words)?;
            (!folder.is_empty()).then(|| (PathBuf::from(folder), access))
        })
}

pub(super) struct Agent {
    pub(super) id: String,
    grants: Vec<Grant>,
    reach: Reach,
}

fn connect(store: &Store) -> Result<rusqlite::Connection, String> {
    store
        .connect()
        .map_err(|error| format!("Misty's data couldn't be opened: {error}"))
}

/// What the person here answered about one agent's folders. A folder that was let to one run for
/// this time only counts just for that run, here.
fn reach(connection: &rusqlite::Connection, agent: &str) -> Result<Reach, String> {
    Reach::load(connection, agent, "", None)
}

fn refused(message: impl Into<String>) -> Refusal {
    Refusal::new("agent_not_allowed", message)
}

/// One path a request names, and what it would do there.
struct Wanted {
    path: PathBuf,
    access: Access,
    /// Everything inside counts too.
    whole: bool,
    /// It would be named, moved or taken away, which changes the folder it is in.
    itself: bool,
    /// Where it, with everything in it, would be afterwards.
    lands: Option<PathBuf>,
}

struct Paths<'a> {
    args: &'a Value,
    wanted: Vec<Wanted>,
}

impl Paths<'_> {
    fn text(&self, key: &str) -> Result<&str, Refusal> {
        self.args
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| refused("The request doesn't say which file or folder."))
    }

    fn add(
        &mut self,
        text: &str,
        access: Access,
        whole: bool,
        itself: bool,
    ) -> Result<(), Refusal> {
        self.wanted.push(Wanted {
            path: asked_path(text).map_err(refused)?,
            access,
            whole,
            itself,
            lands: None,
        });
        Ok(())
    }

    fn one(&mut self, key: &str, access: Access) -> Result<(), Refusal> {
        let text = self.text(key)?.to_owned();
        self.add(&text, access, false, false)
    }

    fn list(&mut self, key: &str, access: Access, whole: bool) -> Result<(), Refusal> {
        let list = self
            .args
            .get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| refused("The request doesn't say which files or folders."))?;
        for item in list {
            let text = item
                .as_str()
                .ok_or_else(|| refused("The request doesn't say which files or folders."))?;
            self.add(text, access, whole, whole && access == Access::Write)?;
        }
        Ok(())
    }

    /// A folder something is put in, and the name it gets there.
    fn made(&mut self, folder: &str, name: &str) -> Result<(), Refusal> {
        let (folder, name) = (self.text(folder)?.to_owned(), self.text(name)?.to_owned());
        crate::files::ops::valid_name(&name).map_err(refused)?;
        self.add(&folder, Access::Write, false, false)?;
        let path = asked_path(&folder).map_err(refused)?.join(name);
        self.add(&path.to_string_lossy(), Access::Write, false, false)
    }
}

fn paths(op: &str, args: &Value) -> Result<Vec<Wanted>, Refusal> {
    let mut paths = Paths {
        args,
        wanted: Vec::new(),
    };
    match op {
        "files.hello" | "files.jobs" | "files.job_stop" => {}
        "files.list" | "files.info" | "files.read_head" | "files.thumbnail"
        | "files.folder_size" | "files.find" => paths.one("path", Access::Read)?,
        "files.conflicts" => {
            paths.list("sources", Access::Read, false)?;
            paths.one("dir", Access::Read)?;
        }
        "files.create_folder" => paths.made("dir", "name")?,
        "files.rename" => {
            let path = paths.text("path")?.to_owned();
            paths.add(&path, Access::Write, true, true)?;
            let name = paths.text("name")?.to_owned();
            crate::files::ops::valid_name(&name).map_err(refused)?;
            let new = asked_path(&path).map_err(refused)?.with_file_name(name);
            paths.add(&new.to_string_lossy(), Access::Write, false, false)?;
            paths.wanted[0].lands = Some(new);
        }
        // It tells whether anything in it changed, so all of it counts.
        "files.marks" => paths.list("paths", Access::Read, true)?,
        "files.duplicate" | "files.trash" => paths.list("paths", Access::Write, true)?,
        "files.transfer" => {
            let moves = args.get("move").and_then(Value::as_bool).unwrap_or(true);
            let access = if moves { Access::Write } else { Access::Read };
            paths.list("paths", access, true)?;
            let into = asked_path(paths.text("into")?).map_err(refused)?;
            for wanted in &mut paths.wanted {
                wanted.lands = wanted.path.file_name().map(|name| into.join(name));
            }
            paths.one("into", Access::Write)?;
        }
        "files.send" => {
            let path = paths.text("path")?.to_owned();
            paths.add(&path, Access::Read, true, false)?;
        }
        "files.receive" => paths.made("into", "name")?,
        _ => return Err(refused("Agents can't ask another computer for that.")),
    }
    Ok(paths.wanted)
}

/// Where a path really is, through every link on the way. What isn't there yet keeps its name.
fn resolve(path: &Path) -> Result<PathBuf, Refusal> {
    let mut there = path.to_path_buf();
    let mut rest = Vec::new();
    loop {
        match fs_files::symlink_metadata(&there) {
            Ok(_) => {
                let mut real = files_gate::real_path(&there)
                    .map_err(|_| refused("That path goes through a link that points nowhere."))?;
                real.extend(rest.iter().rev());
                return Ok(real);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let Some(name) = there.file_name().map(ToOwned::to_owned) else {
                    return Err(refused("That path isn't on this computer."));
                };
                rest.push(name);
                there.pop();
            }
            Err(_) => return Err(refused("Misty can't look there.")),
        }
    }
}

fn closed_name(relative: &Path, changes: bool) -> bool {
    closed_to_agents(relative) || (changes && protected(relative).is_some())
}

/// Whether a folder holds anything an agent may not have. One too large to look through counts.
/// `lands` is where the folder would be afterwards.
fn holds_closed(path: &Path, changes: bool, lands: Option<&Path>) -> Result<(), Refusal> {
    if !fs_files::symlink_metadata(path).is_ok_and(|meta| meta.is_dir()) {
        return Ok(());
    }
    let started = Instant::now();
    let mut found = None;
    walk(path, Access::Read, WalkFor::Files, &mut |step| {
        let there = lands.map(|lands| lands.join(step.relative));
        if closed_name(step.relative, changes)
            || there.is_some_and(|there| protected(&there).is_some())
        {
            found = Some("That folder holds something agents can't have, such as keys, .git or the files that tell agents how to work.");
        } else if started.elapsed() > LONGEST_LOOK {
            found = Some("That folder is too large to check for an agent.");
        }
        Ok(if found.is_some() {
            WalkFlow::Stop
        } else {
            WalkFlow::Continue
        })
    })
    .map_err(|_| refused("Misty can't look through that folder."))?;
    match found {
        Some(why) => Err(refused(why)),
        None => Ok(()),
    }
}

/// The folder a path is about: itself when it is one, or else the nearest one it is in.
fn folder_of(real: &Path) -> &Path {
    real.ancestors()
        .find(|place| fs_files::metadata(place).is_ok_and(|meta| meta.is_dir()))
        .unwrap_or(real)
}

impl Agent {
    fn admits(&self, store: &Store, wanted: &Wanted) -> Result<(), Refusal> {
        let real = resolve(&wanted.path)?;
        let changes = wanted.access == Access::Write;
        if closed_name(&wanted.path, changes) || closed_name(&real, changes) {
            return Err(refused("That stays closed to agents."));
        }
        if let Some(lands) = &wanted.lands {
            let there = resolve(lands)?;
            if closed_name(lands, true) || closed_name(&there, true) {
                return Err(refused("Agents can't make that there."));
            }
        }
        let mut needed = vec![real.as_path()];
        // Naming, moving or taking an item away changes the folder it is in.
        if wanted.itself {
            needed.push(real.parent().unwrap_or(&real));
        }
        for path in needed.iter().rev() {
            match self.reach.standing(path, wanted.access) {
                Standing::Open { .. } => {}
                Standing::Closed { refusal, folder } => {
                    connect(store)
                        .and_then(|data| agent_access::follow(&data, &refusal, &folder))
                        .map_err(|error| Refusal::new("failed", error))?;
                    return Err(refused(closed_text(&folder, wanted.access)));
                }
                Standing::Outside => return Err(refused(lacks(folder_of(path), wanted.access))),
            }
        }
        if wanted.whole {
            holds_closed(&real, changes, wanted.lands.as_deref())?;
            let closed = self.reach.closed_within(&real, wanted.access);
            if let Some(folder) = closed.map_err(refused)? {
                return Err(refused(holds_closed_text(&folder, wanted.access)));
            }
        }
        Ok(())
    }
}

fn load(store: &Store, id: String) -> Result<Agent, String> {
    let data = connect(store)?;
    Ok(Agent {
        grants: file_grants::live_on(&data, &id)?,
        reach: reach(&data, &id)?,
        id,
    })
}

/// Whether an agent may use a real path now, for a job that opens it long after its request was
/// checked: another folder or a link may be there by then. Reading takes everything in it.
pub(super) type Admits = Arc<dyn Fn(&Path, Access) -> Result<(), String> + Send + Sync>;

/// By the answers the person gave here.
pub(super) fn admits(store: &Store, agent: &str) -> Admits {
    let (store, id) = (store.clone(), agent.to_owned());
    Arc::new(move |path, access| {
        let wanted = Wanted {
            path: path.to_path_buf(),
            access,
            whole: access == Access::Read,
            itself: false,
            lands: None,
        };
        let agent = load(&store, id.clone())?;
        agent
            .admits(&store, &wanted)
            .map_err(|refused| refused.message)
    })
}

/// The agent a request acts for, once this computer's grants cover all it names.
pub(super) fn check(store: &Store, op: &str, args: &Value) -> Result<Option<Agent>, Refusal> {
    // There the agent is who the folder is given to, and a person on that device decides.
    if matches!(op, "files.allow_agent" | "files.forget_agent") {
        return Ok(None);
    }
    let id = match args.get("agent") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(id)) if !id.trim().is_empty() => id.clone(),
        Some(_) => return Err(refused("The request doesn't say which agent it is for.")),
    };
    let agent = load(store, id).map_err(|error| Refusal::new("failed", error))?;
    if op == "files.hello" {
        return Ok(Some(agent));
    }
    let wanted = paths(op, args)?;
    if wanted.is_empty() && agent.grants.is_empty() {
        return Err(refused(
            "This agent hasn't been given a folder on this computer.",
        ));
    }
    for wanted in wanted {
        agent.admits(store, &wanted)?;
    }
    Ok(Some(agent))
}

/// Leaves out of an answer what the agent may not know of. A greeting tells an agent that has no
/// folder yet where the home folder is, so it can name the one it needs.
pub(super) fn trim(op: &str, agent: &Agent, answer: &mut Value) {
    let open = |entry: &Value| {
        entry["path"].as_str().map(Path::new).is_some_and(|path| {
            let real = resolve(path);
            let real = real.as_deref().unwrap_or(path);
            let standing = agent.reach.standing(real, Access::Read);
            !closed_to_agents(path) && !matches!(standing, Standing::Closed { .. })
        })
    };
    match op {
        "files.list" => {
            if let Some(entries) = answer["entries"].as_array_mut() {
                entries.retain(open);
            }
        }
        "files.find" => {
            if let Some(items) = answer["items"].as_array_mut() {
                items.retain(open);
            }
        }
        "files.hello" => {
            answer["places"] = agent
                .grants
                .iter()
                .map(|grant| {
                    serde_json::json!({
                        "name": crate::files::display_name(&grant.root),
                        "path": grant.root,
                        "kind": "folder",
                    })
                })
                .collect();
        }
        _ => {}
    }
}

/// Keeps a yes for a folder here, which the person gave on a device they allowed. A no they gave
/// here stays until they change it here.
pub(super) fn lend(
    store: &Store,
    agent: &str,
    root: &Path,
    change: bool,
) -> Result<PathBuf, String> {
    if agent.trim().is_empty() {
        return Err("Pick an agent to give this folder to.".into());
    }
    let access = if change { Access::Write } else { Access::Read };
    let folder = files_gate::dir(root, access)
        .map_err(|error| crate::files::failed(root, crate::files::listing::io_text(&error)))?;
    let real = folder.path().to_path_buf();
    // The question named the real folder, so a yes never goes to where a link leads now.
    let asked =
        real == root || cfg!(windows) && files_gate::real_path(root).is_ok_and(|now| now == root);
    if !asked {
        return Err(crate::files::failed(
            root,
            "It isn't the folder you were asked about any more, so the agent didn't get it. Ask it to try again.",
        ));
    }
    if closed_to_agents(&real) || ::files::disk::check_agent(&real, access).is_err() {
        return Err("That folder stays closed to agents.".into());
    }
    may_be_asked(&real)?;
    let connection = connect(store)?;
    if let Standing::Closed { folder, .. } = reach(&connection, agent)?.standing(&real, access) {
        return Err(closed_text(&folder, access));
    }
    let kept = agent_access::allow(&connection, agent, &real, access)?;
    ::files::allow_shared_folder(&kept.root, Access::Write);
    Ok(kept.root)
}

/// Forgets the yes for one folder, or for all of them, so the agent has to ask again.
pub(super) fn take_back(store: &Store, agent: &str, root: Option<&Path>) -> Result<(), String> {
    let connection = connect(store)?;
    for grant in file_grants::live_on(&connection, agent)? {
        if root.is_none_or(|root| {
            grant.root == root || files_gate::real_path(root).is_ok_and(|real| real == grant.root)
        }) {
            agent_access::forget(&connection, agent, None, &grant.root)?;
            super::work::stop_for_agent(agent, &grant.root);
        }
    }
    Ok(())
}
