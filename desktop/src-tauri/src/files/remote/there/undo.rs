//! Undo for changes that touched another computer, kept in the same list as the ones made here.
//! What was put in a Trash is put back first, and what was made goes to the Trash only after that,
//! so there is never a moment when undoing leaves no copy. Something that changed since is left.
use std::{collections::HashMap, path::Path, time::Duration};

use ::files::disk::walk::WalkFor;
use serde_json::{json, Value};

use super::super::changes::{put_back, PuttingBack};
use super::{
    ask::{signed_in, Ask},
    paths::{name_of, parent_of},
    wait, within,
};
use crate::files::{
    failed, trash,
    undo::{self, Change},
};

/// How an item was isn't known, so it counts as changed.
const UNKNOWN: &str = "Misty can't tell whether it changed since, so it was left as it is.";
const LEFT: &str = "The copies were left where they are.";
/// A window's change is done by now, so noting it may not take long.
const NOTE_WAIT: Duration = Duration::from_secs(10);
/// Longer than a page waits, since a copied folder may hold a lot.
pub(super) const MARK_WAIT: Duration = Duration::from_secs(20);
const LOOK_EVERY: Duration = Duration::from_millis(500);

/// `device` is None for this computer, whose own items the undo list compares itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub(super) device: Option<String>,
    pub(super) path: String,
    /// What it was there with all that is in it. None when that isn't known.
    pub(super) mark: Option<String>,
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

/// What was made there, each with its mark if that computer says it in time.
pub(super) async fn made_there(ask: &Ask, paths: Vec<String>, limit: Duration) -> Vec<Made> {
    let marks = ask.as_far("files.marks", json!({ "paths": &paths }));
    let (rows, _) = within(limit, marks).await.unwrap_or_default();
    let marks: HashMap<&str, &str> = rows
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| Some((row["path"].as_str()?, row["mark"].as_str()?)))
        .collect();
    paths
        .into_iter()
        .map(|path| Made {
            device: Some(ask.device.clone()),
            mark: marks.get(path.as_str()).map(|mark| (*mark).to_owned()),
            path,
        })
        .collect()
}

/// The ids in what `files.trash` answered.
pub(super) fn ids_of(answer: &Value) -> Vec<String> {
    answer["trashed"]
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
            let paths: Vec<String> = match &result["created"] {
                Value::Array(paths) => paths
                    .iter()
                    .filter_map(|path| path.as_str().map(str::to_owned))
                    .collect(),
                _ => result["path"]
                    .as_str()
                    .map(str::to_owned)
                    .into_iter()
                    .collect(),
            };
            if paths.is_empty() {
                return;
            }
            change.made = made_there(ask, paths, NOTE_WAIT).await;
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
    /// An original isn't known to be back, or never can be.
    missing: bool,
    gone: bool,
}

impl Undone {
    fn went_wrong(&mut self, error: impl Into<String>) {
        self.error.get_or_insert(error.into());
    }

    fn put_back(&mut self, device: Option<&str>, ids: Vec<String>) {
        let (done, error) = match device {
            None => (put_back(&ids), None),
            Some(device) => match asking(device) {
                Ok(ask) => {
                    let args = json!({ "ids": &ids });
                    let (answer, error) = wait(ask.as_far("files.put_back", args));
                    let done: PuttingBack = serde_json::from_value(answer).unwrap_or_default();
                    let made = wait(made_there(&ask, done.created.clone(), MARK_WAIT));
                    self.opposite.made.extend(made);
                    (done, error.map(String::from))
                }
                Err(error) => (PuttingBack::default(), Some(error)),
            },
        };
        if device.is_none() {
            let made = done.created.iter().map(|path| Made {
                device: None,
                path: path.clone(),
                mark: None,
            });
            self.opposite.made.extend(made);
        }
        self.gone |= !done.gone.is_empty();
        // Whatever that computer didn't say of an item, it may still be in the Trash.
        let stay: Vec<String> = ids
            .into_iter()
            .filter(|id| !done.back.contains(id) && !done.gone.contains(id))
            .collect();
        self.missing |= self.gone || !stay.is_empty();
        self.left.binned.extend(binned(device, stay));
        if let Some(error) = done
            .failed
            .into_iter()
            .next()
            .map(|failure| failure.error)
            .or(error)
        {
            self.went_wrong(error);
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
                mark: None,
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
        let mut made = made.into_iter();
        for one in made.by_ref() {
            let Some(mark) = &one.mark else {
                self.went_wrong(failed(Path::new(name_of(&one.path)), UNKNOWN));
                continue;
            };
            // That computer compares it right before it goes, so nothing newer goes with it.
            let args = json!({ "paths": [&one.path], "mark": mark });
            match wait(ask.call("files.trash", args)) {
                Ok(answer) => {
                    let failure = &answer["failed"][0];
                    if let Some(error) = failure["error"].as_str() {
                        self.went_wrong(error);
                        if failure["code"] != "changed" {
                            self.left.made.push(one);
                        }
                    }
                    let ids = ids_of(&answer);
                    self.opposite.binned.extend(binned(Some(device), ids));
                }
                Err(error) => {
                    let of_item = error.of_item();
                    self.went_wrong(error);
                    self.left.made.push(one);
                    if !of_item {
                        break;
                    }
                }
            }
        }
        self.left.made.extend(made);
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
        at = finished(ask, &started["jobs"][0]).await?;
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
    // The copies may be all that is left of what isn't back.
    if undone.missing {
        let copies = !(change.made.is_empty() && change.moved.is_empty());
        if undone.gone && copies {
            let why = undone.error.take().unwrap_or_default();
            let never = if undone.left.binned.is_empty() {
                " This can't be undone any more."
            } else {
                ""
            };
            undone.error = Some(format!("{why} {LEFT}{never}").trim().to_owned());
        } else if !undone.gone {
            undone.left.made = change.made;
            undone.left.moved = change.moved;
        }
        undone.went_wrong("Not everything could be put back. Try again.");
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
