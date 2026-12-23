//! Undo for changes that touched another computer, kept in the same list as the ones made here.
//! What was put in a Trash is put back first, and what was made goes to the Trash only after that,
//! so there is never a moment when undoing leaves no copy. Something that changed since is left.
use std::{collections::HashMap, path::Path, time::Duration};

use ::files::disk::walk::WalkFor;
use serde_json::{json, Value};

use super::{
    ask::{signed_in, Ask},
    paths::{joined, name_of, parent_of},
    wait, within,
};
use crate::files::{
    failed,
    transfer::TransferResult,
    trash,
    undo::{self, Change},
};

const CHANGED: &str = "It changed since, so it was left as it is.";
/// A window's change is done by now, so noting it may not take long.
const NOTE_WAIT: Duration = Duration::from_secs(10);
const LOOK_EVERY: Duration = Duration::from_millis(500);

/// A file's size and date there. A folder's date says only whether something was added or removed.
type Seen = (u64, i64);

/// `device` is None for this computer, whose own items the undo list compares itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub(super) device: Option<String>,
    pub(super) path: String,
    pub(super) seen: Option<Seen>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Binned {
    pub(super) device: Option<String>,
    pub(super) id: String,
}

/// Moved or renamed within one other computer.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub(super) device: String,
    pub(super) from: String,
    pub(super) to: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Elsewhere {
    pub(super) made: Vec<Made>,
    pub(super) binned: Vec<Binned>,
    pub(super) moved: Vec<Moved>,
}

impl Elsewhere {
    pub(in crate::files) fn is_empty(&self) -> bool {
        self.made.is_empty() && self.binned.is_empty() && self.moved.is_empty()
    }

    /// What it made on this computer.
    pub(in crate::files) fn here(&self) -> impl Iterator<Item = &Path> {
        self.made
            .iter()
            .filter(|made| made.device.is_none())
            .map(|made| Path::new(&made.path))
    }
}

/// How each of these is there now. Only what could be read is in it.
pub(super) async fn seen_now(ask: &Ask, paths: &[String]) -> HashMap<String, Seen> {
    let mut folders: Vec<&str> = paths.iter().filter_map(|path| parent_of(path)).collect();
    folders.sort_unstable();
    folders.dedup();
    let mut found = HashMap::new();
    for folder in folders {
        let Ok(listing) = ask
            .call("files.list", json!({ "path": folder, "hidden": true }))
            .await
        else {
            continue;
        };
        for entry in listing["entries"].as_array().into_iter().flatten() {
            let path = joined(folder, entry["name"].as_str().unwrap_or_default());
            if paths.contains(&path) {
                let seen = (
                    entry["size"].as_u64().unwrap_or(0),
                    entry["modifiedMs"].as_i64().unwrap_or(0),
                );
                found.insert(path, seen);
            }
        }
    }
    found
}

pub(super) async fn made_there(ask: &Ask, paths: Vec<String>) -> Vec<Made> {
    let seen = seen_now(ask, &paths).await;
    paths
        .into_iter()
        .map(|path| Made {
            device: Some(ask.device.clone()),
            seen: seen.get(&path).copied(),
            path,
        })
        .collect()
}

pub(super) fn ids_of(trashed: &Value) -> Vec<String> {
    trashed
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["id"].as_str().map(str::to_owned))
        .collect()
}

pub(super) fn binned(device: Option<&str>, ids: Vec<String>) -> Vec<Binned> {
    ids.into_iter()
        .map(|id| Binned {
            device: device.map(str::to_owned),
            id,
        })
        .collect()
}

/// Keeps what a window just changed on another computer, so that Undo there means that change and
/// not an older one here.
pub(super) async fn note(window: &str, ask: &Ask, op: &str, input: &Value, result: &Value) {
    let mut change = Elsewhere::default();
    let label = match op {
        "files.trash" => {
            change.binned = binned(Some(&ask.device), ids_of(result));
            "Move to Trash"
        }
        "files.create_folder" | "files.duplicate" => {
            let paths: Vec<String> = match result {
                Value::Array(paths) => paths
                    .iter()
                    .filter_map(|path| path.as_str().map(str::to_owned))
                    .collect(),
                entry => entry["path"]
                    .as_str()
                    .map(str::to_owned)
                    .into_iter()
                    .collect(),
            };
            let Some(made) = within(NOTE_WAIT, made_there(ask, paths)).await else {
                return;
            };
            change.made = made;
            if op == "files.duplicate" {
                "Duplicate"
            } else {
                "New Folder"
            }
        }
        "files.rename" => {
            if let (Some(from), Some(to)) = (input["path"].as_str(), result["path"].as_str()) {
                if from != to {
                    change.moved.push(Moved {
                        device: ask.device.clone(),
                        from: from.to_owned(),
                        to: to.to_owned(),
                    });
                }
            }
            "Rename"
        }
        _ => return,
    };
    keep(window, label, change);
}

pub(super) fn keep(window: &str, label: &'static str, change: Elsewhere) {
    if !change.is_empty() {
        undo::record(window, label, Change::Elsewhere(change));
    }
}

/// What came of undoing: what redoes it, what is still to undo, and the first thing that went wrong.
#[derive(Default)]
pub(in crate::files) struct Undone {
    pub(in crate::files) opposite: Elsewhere,
    pub(in crate::files) left: Elsewhere,
    pub(in crate::files) error: Option<String>,
}

impl Undone {
    fn went_wrong(&mut self, error: impl Into<String>) {
        self.error.get_or_insert(error.into());
    }

    fn put_back(&mut self, device: Option<&str>, ids: Vec<String>) {
        let Some(device) = device else {
            let (result, stay) = trash::put_back_for(&ids, WalkFor::Files);
            self.left.binned.extend(binned(None, stay));
            for path in result.created {
                self.opposite.made.push(Made {
                    device: None,
                    path,
                    seen: None,
                });
            }
            if let Some(failure) = result.failed.into_iter().next() {
                self.went_wrong(failure.error);
            }
            return;
        };
        let ask = match asking(device) {
            Ok(ask) => ask,
            Err(error) => {
                self.left.binned.extend(binned(Some(device), ids));
                return self.went_wrong(error);
            }
        };
        match wait(ask.call("files.put_back", json!({ "ids": &ids }))) {
            Ok(answer) => {
                let result: TransferResult = serde_json::from_value(answer).unwrap_or_default();
                self.opposite
                    .made
                    .extend(wait(made_there(&ask, result.created)));
                if let Some(failure) = result.failed.into_iter().next() {
                    self.went_wrong(failure.error);
                }
            }
            Err(error) => {
                self.left.binned.extend(binned(Some(device), ids));
                self.went_wrong(error);
            }
        }
    }

    fn trash_here(&mut self, made: Vec<Made>, same: &Same<'_>) {
        let mut paths = Vec::new();
        for made in made {
            match same(Path::new(&made.path)) {
                Ok(()) => paths.push(Path::new(&made.path).to_path_buf()),
                Err((error, again)) => {
                    self.went_wrong(error);
                    if again {
                        self.left.made.push(made);
                    }
                }
            }
        }
        let (trashed, failures) = trash::trash_for(&paths, WalkFor::Files);
        let ids = trashed.into_iter().map(|item| item.id).collect();
        self.opposite.binned.extend(binned(None, ids));
        for failure in failures {
            self.went_wrong(failure.error);
            self.left.made.push(Made {
                device: None,
                path: failure.path,
                seen: None,
            });
        }
    }

    fn trash_there(&mut self, device: &str, made: Vec<Made>) {
        let ask = match asking(device) {
            Ok(ask) => ask,
            Err(error) => {
                self.left.made.extend(made);
                return self.went_wrong(error);
            }
        };
        let paths: Vec<String> = made.iter().map(|made| made.path.clone()).collect();
        let now = wait(seen_now(&ask, &paths));
        let (same, changed): (Vec<Made>, Vec<Made>) = made
            .into_iter()
            .partition(|made| made.seen.is_some() && now.get(&made.path) == made.seen.as_ref());
        if let Some(made) = changed.first() {
            self.went_wrong(failed(Path::new(name_of(&made.path)), CHANGED));
        }
        if same.is_empty() {
            return;
        }
        let paths: Vec<&str> = same.iter().map(|made| made.path.as_str()).collect();
        let (trashed, error) = wait(ask.as_far("files.trash", json!({ "paths": paths })));
        let ids = ids_of(&trashed);
        if let Some(error) = error {
            self.went_wrong(error);
            if ids.is_empty() {
                self.left.made.extend(same);
            }
        }
        self.opposite.binned.extend(binned(Some(device), ids));
    }

    fn move_back(&mut self, moved: Moved) {
        let ask = match asking(&moved.device) {
            Ok(ask) => ask,
            Err(error) => {
                self.left.moved.push(moved);
                return self.went_wrong(error);
            }
        };
        match wait(moved_back(&ask, &moved)) {
            Ok(to) => self.opposite.moved.push(Moved {
                device: moved.device,
                from: moved.to,
                to,
            }),
            Err(error) => {
                self.left.moved.push(moved);
                self.went_wrong(error);
            }
        }
    }
}

fn asking(device: &str) -> Result<Ask, String> {
    signed_in().map(|server| Ask::person(server, device))
}

/// Gives an item its old place and name again. Never onto something that is there now.
async fn moved_back(ask: &Ask, moved: &Moved) -> Result<String, String> {
    let mut at = moved.to.clone();
    let home = parent_of(&moved.from).ok_or("It has no folder to go back to.")?;
    if parent_of(&at) != Some(home) {
        let started = ask
            .call(
                "files.transfer",
                json!({ "paths": [at], "into": home, "move": true, "conflict": "keep_both" }),
            )
            .await?;
        at = finished(ask, &started["job"]).await?;
    }
    let name = name_of(&moved.from);
    if name_of(&at) != name {
        let entry = ask
            .call("files.rename", json!({ "path": at, "name": name }))
            .await?;
        at = entry["path"].as_str().unwrap_or(&moved.from).to_owned();
    }
    Ok(at)
}

async fn finished(ask: &Ask, job: &Value) -> Result<String, String> {
    loop {
        let rows = ask.call("files.jobs", json!({ "ids": [job] })).await?;
        let row = &rows[0];
        match row["state"].as_str() {
            Some("queued" | "running" | "paused") => tokio::time::sleep(LOOK_EVERY).await,
            Some("completed") if row["created"][0].is_string() => {
                return Ok(row["created"][0].as_str().unwrap_or_default().to_owned())
            }
            _ => {
                return Err(row["error"]
                    .as_str()
                    .unwrap_or("It couldn't be moved back.")
                    .to_owned())
            }
        }
    }
}

/// Whether an item here is still as it was, or why not and whether to keep it for another try.
pub(in crate::files) type Same<'a> = dyn Fn(&Path) -> Result<(), (String, bool)> + 'a;

fn by_device<T>(items: Vec<T>, of: impl Fn(&T) -> Option<String>) -> Vec<(Option<String>, Vec<T>)> {
    let mut groups: Vec<(Option<String>, Vec<T>)> = Vec::new();
    for item in items {
        let device = of(&item);
        match groups.iter_mut().find(|(held, _)| *held == device) {
            Some((_, group)) => group.push(item),
            None => groups.push((device, vec![item])),
        }
    }
    groups
}

/// Needs a thread of its own, since it waits for the other computer.
pub(in crate::files) fn revert(change: Elsewhere, same: &Same<'_>) -> Undone {
    let mut undone = Undone::default();
    for (device, group) in by_device(change.binned, |item| item.device.clone()) {
        let ids = group.into_iter().map(|item| item.id).collect();
        undone.put_back(device.as_deref(), ids);
    }
    if undone.error.is_some() {
        // The copies may be all that is left of what couldn't be put back.
        undone.left.made = change.made;
        undone.left.moved = change.moved;
        return undone;
    }
    for (device, made) in by_device(change.made, |made| made.device.clone()) {
        match device {
            None => undone.trash_here(made, same),
            Some(device) => undone.trash_there(&device, made),
        }
    }
    // Last first, since an item may have moved to a place an earlier one had just left.
    for moved in change.moved.into_iter().rev() {
        undone.move_back(moved);
    }
    undone.left.moved.reverse();
    undone
}
