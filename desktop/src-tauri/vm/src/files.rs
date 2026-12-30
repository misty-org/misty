//! Copies a job's files into the machine before a command and what changed back out after it. Nothing is shared.
//!
//! The machine belongs to the Bot, so nothing it says about its files is believed. A path that leaves the folder, a
//! Git folder, a link that leads outside and a file that goes through a link are never written here. What the project
//! ignores stays in the machine: folders like `node_modules` are made for Linux and are of no use here.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use cap_std::ambient_authority;
use cap_std::fs::{Dir, MetadataExt, OpenOptions, PermissionsExt};
use microsandbox::ExecEvent;
use serde::Deserialize;
use serde_json::json;
use tokio::sync::mpsc;

use crate::machines::Machine;
use crate::notes::{self, Both, Kind, Notes, Seen};
use crate::wire::{Answer, Sync, Trouble};

const TOOL: &str = "/usr/local/lib/misty/files";
const WORK: &str = "/home/bot/work/";
const MOST_FILES: usize = 200_000;
const LARGEST_FILE: u64 = 512 * 1024 * 1024;
const MOST_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const LONGEST_LIST: usize = 64 * 1024 * 1024;
const LONGEST_COPY: Duration = Duration::from_secs(300);
const PART: usize = 64 * 1024;
/// How many paths an answer names. The numbers are always whole.
const MOST_NAMED: usize = 100;

/// Whether a file system would take this name for `.git`, whatever it looks like.
fn is_git(name: &str) -> bool {
    let plain: String = name
        .chars()
        // A Mac's file system leaves these out when it compares names.
        .filter(|c| !matches!(c, '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}'))
        .collect::<String>()
        .trim_end_matches(['.', ' '])
        .to_lowercase();
    plain == ".git" || plain == "git~1"
}

/// The parts of a path that stays in its folder, or nothing.
fn parts(path: &str) -> Option<Vec<&str>> {
    if path.is_empty() || path.len() > 4096 || path.contains('\0') {
        return None;
    }
    let parts: Vec<&str> = path.split('/').collect();
    let fine = parts.iter().all(|part| {
        !part.is_empty() && *part != "." && *part != ".." && part.len() <= 255 && !is_git(part)
    });
    fine.then_some(parts)
}

/// Whether a link at `path` stays in the folder. Going up is only allowed at the start: after a name that may itself be
/// a link, nobody knows where `..` leads.
fn stays(path: &str, leads: &str) -> bool {
    if leads.is_empty() || leads.starts_with('/') || leads.contains('\0') || leads.len() > 4096 {
        return false;
    }
    let Some(own) = parts(path) else { return false };
    let mut depth = own.len() - 1;
    let mut named = false;
    for part in leads.split('/') {
        match part {
            "" | "." => {}
            ".." if named || depth == 0 => return false,
            ".." => depth -= 1,
            name if is_git(name) => return false,
            _ => named = true,
        }
    }
    true
}

fn seen(dir: &Dir, path: &str) -> io::Result<Option<Seen>> {
    let found = match dir.symlink_metadata(path) {
        Ok(found) => found,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound
                    | io::ErrorKind::NotADirectory
                    // A folder on the way is a link that leads outside.
                    | io::ErrorKind::PermissionDenied
            ) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let changed = found
        .mtime()
        .saturating_mul(1_000_000_000)
        .saturating_add(found.mtime_nsec());
    if found.is_symlink() {
        let leads = dir.read_link_contents(path)?;
        return Ok(leads.to_str().map(|leads| Seen {
            kind: Kind::Link,
            size: 0,
            changed: 0,
            runs: false,
            leads: Some(leads.to_owned()),
        }));
    }
    Ok(found.is_file().then(|| Seen {
        kind: Kind::File,
        size: found.len(),
        changed,
        runs: found.mode() & 0o100 != 0,
        leads: None,
    }))
}

/// Whether this is another branch's working folder. It lies in the project, but belongs to a chat of its own.
fn is_worktree(path: &Path) -> bool {
    let git = path.join(".git");
    std::fs::symlink_metadata(&git).is_ok_and(|about| about.is_file() && about.len() < 8192)
        && std::fs::read_to_string(&git).is_ok_and(|words| {
            words.starts_with("gitdir:") && words.replace('\\', "/").contains("/worktrees/")
        })
}

/// What the folder holds here: what the project doesn't ignore, and `more`, which belongs to it anyway.
fn look_here<'a>(
    root: &Path,
    dir: &Dir,
    more: impl Iterator<Item = &'a String>,
) -> Result<BTreeMap<String, Seen>, Trouble> {
    let mut paths: BTreeSet<String> = more.filter(|path| parts(path).is_some()).cloned().collect();
    let walk = ignore::WalkBuilder::new(root)
        .hidden(false)
        .parents(false)
        .ignore(false)
        .git_global(false)
        .git_exclude(false)
        .require_git(false)
        .follow_links(false)
        .filter_entry(|entry| {
            !entry.file_name().to_str().is_some_and(is_git)
                && !(entry.depth() > 0 && is_worktree(entry.path()))
        })
        .build();
    for entry in walk.flatten() {
        if entry.file_type().is_none_or(|kind| kind.is_dir()) {
            continue;
        }
        let path = entry.path().strip_prefix(root).ok().and_then(Path::to_str);
        if let Some(path) = path.filter(|path| parts(path).is_some()) {
            paths.insert(path.to_owned());
        }
        if paths.len() > MOST_FILES {
            return Err(Trouble::new(
                "too_much",
                format!("This project has more than {MOST_FILES} files, too many to copy."),
            ));
        }
    }
    let mut here = BTreeMap::new();
    for path in paths {
        if let Some(found) = seen(dir, &path).map_err(Trouble::failed)? {
            here.insert(path, found);
        }
    }
    Ok(here)
}

struct Parts(mpsc::Sender<Vec<u8>>);

impl Write for Parts {
    fn write(&mut self, part: &[u8]) -> io::Result<usize> {
        self.0
            .blocking_send(part.to_vec())
            .map_err(|_| io::Error::other("The machine stopped reading."))?;
        Ok(part.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Joined {
    from: mpsc::Receiver<Vec<u8>>,
    part: Vec<u8>,
    at: usize,
}

impl Read for Joined {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        while self.at == self.part.len() {
            match self.from.blocking_recv() {
                Some(part) => (self.part, self.at) = (part, 0),
                None => return Ok(0),
            }
        }
        let count = into.len().min(self.part.len() - self.at);
        into[..count].copy_from_slice(&self.part[self.at..self.at + count]);
        self.at += count;
        Ok(count)
    }
}

/// Runs Misty's file tool in the machine, as the Bot's user, with something to read and somewhere to write.
async fn tool(
    machine: &Machine,
    what: &str,
    to: &str,
    mut input: mpsc::Receiver<Vec<u8>>,
    output: mpsc::Sender<Vec<u8>>,
) -> Result<(), Trouble> {
    let args = [what.to_owned(), to.to_owned()];
    let mut runs = machine
        .sandbox
        .exec_stream_with(TOOL, |run| run.args(args).user("bot").stdin_pipe())
        .await
        .map_err(Trouble::failed)?;
    let control = runs.control();
    let sink = runs
        .take_stdin()
        .ok_or_else(|| Trouble::failed("The machine takes no files."))?;
    let writes = async {
        while let Some(part) = input.recv().await {
            sink.write(&part).await?;
        }
        sink.close().await
    };
    let reads = async {
        let (mut code, mut said) = (None, Vec::new());
        while let Some(event) = runs.recv().await {
            match event {
                ExecEvent::Stdout(part) => {
                    if output.send(part.to_vec()).await.is_err() {
                        let _ = runs.kill().await;
                        return Err(Trouble::failed("The machine sent too much."));
                    }
                }
                ExecEvent::Stderr(part) if said.len() < 8 * 1024 => said.extend_from_slice(&part),
                ExecEvent::Exited { code: exited } => code = Some(exited),
                ExecEvent::Failed(why) => return Err(Trouble::failed(format!("{why:?}"))),
                _ => {}
            }
        }
        match code {
            Some(0) => Ok(()),
            _ => Err(Trouble::failed(format!(
                "Files couldn't be copied: {}",
                String::from_utf8_lossy(&said).trim()
            ))),
        }
    };
    tokio::pin!(writes);
    tokio::pin!(reads);
    let mut wrote = false;
    let both = async {
        loop {
            tokio::select! {
                done = &mut reads => return done,
                // When writing fails, the tool has ended, and says why itself.
                _ = &mut writes, if !wrote => wrote = true,
            }
        }
    };
    match tokio::time::timeout(LONGEST_COPY, both).await {
        Ok(done) => done,
        Err(_) => {
            let _ = control.kill().await;
            Err(Trouble::failed("Copying files took too long."))
        }
    }
}

#[derive(Deserialize)]
struct Listed {
    #[serde(rename = "p")]
    path: String,
    #[serde(flatten)]
    seen: Seen,
}

/// What the machine has. `known` are files it had last time, which are listed even when a rule ignores them now.
async fn look_there(
    machine: &Machine,
    to: &str,
    known: impl Iterator<Item = &String>,
) -> Result<BTreeMap<String, Seen>, Trouble> {
    let asks = known.map(String::as_str).collect::<Vec<_>>().join("\0");
    let (send, input) = mpsc::channel(1);
    let (output, mut said) = mpsc::channel::<Vec<u8>>(16);
    let _ = send.send(asks.into_bytes()).await;
    drop(send);
    let gathers = async {
        let mut all = Vec::new();
        while let Some(part) = said.recv().await {
            all.extend_from_slice(&part);
            if all.len() > LONGEST_LIST {
                break;
            }
        }
        drop(said);
        all
    };
    let (ran, all) = tokio::join!(tool(machine, "list", to, input, output), gathers);
    ran?;
    let there: BTreeMap<String, Seen> = all
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .filter_map(|line| serde_json::from_slice::<Listed>(line).ok())
        .map(|listed| (listed.path, listed.seen))
        .collect();
    if there.len() > MOST_FILES {
        return Err(Trouble::new(
            "too_much",
            format!("There are more than {MOST_FILES} new files, too many to copy."),
        ));
    }
    Ok(there)
}

fn check(sync: &Sync) -> Result<(PathBuf, Dir), Trouble> {
    let inside = sync.to.strip_prefix(WORK).and_then(parts);
    if inside.is_none() {
        return Err(Trouble::new("unknown", "Files can't be copied to there."));
    }
    let root = PathBuf::from(&sync.root);
    let dir = Dir::open_ambient_dir(&root, ambient_authority()).map_err(Trouble::failed)?;
    Ok((root, dir))
}

/// Brings the machine up to what the folder holds here.
pub async fn push(machine: &Machine, sync: &Sync) -> Answer {
    let (root, dir) = check(sync)?;
    let notes_at = PathBuf::from(&sync.notes);
    let mut notes = notes::read(&notes_at);
    let more: Vec<String> = sync.always.iter().chain(notes.keys()).cloned().collect();
    let (here, dir) = tokio::task::spawn_blocking(move || {
        look_here(&root, &dir, more.iter()).map(|here| (here, dir))
    })
    .await
    .map_err(Trouble::failed)??;

    let mut left_out: Vec<(String, &'static str)> = Vec::new();
    let mut sends: Vec<(String, Seen)> = Vec::new();
    let mut bytes = 0u64;
    for (path, now) in &here {
        if notes
            .get(path)
            .is_some_and(|both| both.here.as_ref() == Some(now))
        {
            continue;
        }
        let why = match (&now.kind, &now.leads) {
            (Kind::Link, Some(leads)) if stays(path, leads) => None,
            (Kind::Link, _) => Some("it is a link that leads outside the project"),
            (Kind::File, _) if now.size > LARGEST_FILE => Some("it is too large"),
            (Kind::File, _) => None,
        };
        if let Some(why) = why {
            left_out.push((path.clone(), why));
            continue;
        }
        bytes += now.size;
        sends.push((path.clone(), now.clone()));
    }
    if bytes > MOST_BYTES {
        return Err(Trouble::new(
            "too_much",
            "This project is larger than 2 GB, too large to copy into the Bot's computer.",
        ));
    }
    let gone: Vec<String> = notes
        .iter()
        .filter(|(path, both)| both.here.is_some() && !here.contains_key(*path))
        .map(|(path, _)| path.clone())
        .collect();

    if !sends.is_empty() || !gone.is_empty() {
        let (send, input) = mpsc::channel(16);
        let (output, mut said) = mpsc::channel::<Vec<u8>>(1);
        let (packed, removed) = (sends.clone(), gone.clone());
        let packs = tokio::task::spawn_blocking(move || pack(&dir, &packed, &removed, Parts(send)));
        let quiet = async { while said.recv().await.is_some() {} };
        let (ran, packed, ()) =
            tokio::join!(tool(machine, "put", &sync.to, input, output), packs, quiet);
        ran?;
        packed.map_err(Trouble::failed)?.map_err(Trouble::failed)?;
        for path in &gone {
            notes.remove(path);
        }
        let there = look_there(
            machine,
            &sync.to,
            notes.keys().chain(sends.iter().map(|(path, _)| path)),
        )
        .await?;
        for (path, now) in &sends {
            let Some(arrived) = there.get(path) else {
                // Without a note it goes along again the next time.
                notes.remove(path);
                left_out.push((path.clone(), "it couldn't be read"));
                continue;
            };
            notes.insert(
                path.clone(),
                Both {
                    here: Some(now.clone()),
                    there: Some(arrived.clone()),
                },
            );
        }
        notes::write(&notes_at, &notes).map_err(Trouble::failed)?;
    }
    Ok(json!({
        "sent": sends.len(),
        "removed": gone.len(),
        "bytes": bytes,
        "left_out": named(&left_out),
    }))
}

fn named(left_out: &[(String, &'static str)]) -> Vec<serde_json::Value> {
    left_out
        .iter()
        .take(MOST_NAMED)
        .map(|(path, why)| json!({ "path": path, "why": why }))
        .collect()
}

/// First the length of the list of what to remove and the list, then the files as one tar.
fn pack(dir: &Dir, sends: &[(String, Seen)], gone: &[String], to: Parts) -> io::Result<()> {
    let mut to = io::BufWriter::with_capacity(PART, to);
    let list = gone.join("\0");
    to.write_all(&(list.len() as u64).to_be_bytes())?;
    to.write_all(list.as_bytes())?;
    let mut tar = tar::Builder::new(to);
    for (path, seen) in sends {
        let mut header = tar::Header::new_gnu();
        header.set_mode(if seen.runs { 0o755 } else { 0o644 });
        header.set_mtime(u64::try_from(seen.changed / 1_000_000_000).unwrap_or(0));
        if let (Kind::Link, Some(leads)) = (&seen.kind, &seen.leads) {
            header.set_entry_type(tar::EntryType::Symlink);
            header.set_size(0);
            tar.append_link(&mut header, path, leads)?;
            continue;
        }
        // It may have changed or gone since it was seen. What the header says is what follows.
        let file: Box<dyn Read> = match dir.open(path) {
            Ok(file) => Box::new(file),
            Err(_) => continue,
        };
        header.set_entry_type(tar::EntryType::Regular);
        header.set_size(seen.size);
        tar.append_data(&mut header, path, file.chain(io::repeat(0)).take(seen.size))?;
    }
    tar.into_inner()?.flush()
}

/// Brings what the machine changed back here.
pub async fn pull(machine: &Machine, sync: &Sync) -> Answer {
    let (_, dir) = check(sync)?;
    let notes_at = PathBuf::from(&sync.notes);
    let mut notes = notes::read(&notes_at);
    let there = look_there(machine, &sync.to, notes.keys()).await?;
    let plan = Plan::of(&dir, &notes, &there).map_err(Trouble::failed)?;

    let mut brought = Vec::new();
    let mut left_out = plan.left_out;
    let mut kept = plan.kept;
    if !plan.wants.is_empty() {
        let (send, input) = mpsc::channel(1);
        let (output, said) = mpsc::channel(16);
        let asks: Vec<&str> = plan.wants.iter().map(|(path, _)| path.as_str()).collect();
        let _ = send.send(asks.join("\0").into_bytes()).await;
        drop(send);
        let wants: BTreeMap<String, Seen> = plan.wants.into_iter().collect();
        let into = dir.try_clone().map_err(Trouble::failed)?;
        let before: BTreeMap<String, Seen> = notes
            .iter()
            .filter(|(path, _)| wants.contains_key(*path))
            .filter_map(|(path, both)| Some((path.clone(), both.here.clone()?)))
            .collect();
        let unpacks = tokio::task::spawn_blocking(move || {
            let from = Joined {
                from: said,
                part: Vec::new(),
                at: 0,
            };
            let mut done = Unpacked::default();
            let ended = unpack(&into, wants, &before, from, &mut done);
            (done, ended)
        });
        let (ran, unpacked) = tokio::join!(tool(machine, "get", &sync.to, input, output), unpacks);
        let (unpacked, ended) = unpacked.map_err(Trouble::failed)?;
        // What arrived is kept in the notes even when the rest didn't.
        for (path, both) in unpacked.brought {
            notes.insert(path.clone(), both);
            brought.push(path);
        }
        left_out.extend(unpacked.left_out);
        kept.extend(unpacked.kept);
        // When the tool ended early, the tar only looks cut off.
        let trouble = match (ran, ended) {
            (_, Err(error)) if error.kind() != io::ErrorKind::UnexpectedEof => {
                Some(Trouble::failed(error))
            }
            (Err(trouble), _) => Some(trouble),
            (Ok(()), Err(error)) => Some(Trouble::failed(error)),
            (Ok(()), Ok(())) => None,
        };
        if let Some(trouble) = trouble {
            notes::write(&notes_at, &notes).map_err(Trouble::failed)?;
            return Err(trouble);
        }
    }
    let mut removed = 0;
    for path in plan.gone {
        // Copying took a while, and it may have been changed here meanwhile.
        let now = seen(&dir, &path).map_err(Trouble::failed)?;
        if now.is_some() && now != notes.get(&path).and_then(|both| both.here.clone()) {
            kept.push(path);
            continue;
        }
        if dir.remove_file(&path).is_ok() {
            removed += 1;
        }
        notes.remove(&path);
    }
    for path in &plan.forgotten {
        notes.remove(path);
    }
    for path in &kept {
        let both = notes.entry(path.clone()).or_default();
        // Told once. The next time, this side is copied in again.
        both.there = there.get(path).cloned();
        both.here = None;
    }
    notes::write(&notes_at, &notes).map_err(Trouble::failed)?;
    Ok(json!({
        "brought": brought.len(),
        "removed": removed,
        "changed": brought.iter().take(MOST_NAMED).collect::<Vec<_>>(),
        "kept": kept.iter().take(MOST_NAMED).collect::<Vec<_>>(),
        "left_out": named(&left_out),
    }))
}

/// What has to happen here, decided before anything does.
#[derive(Default)]
struct Plan {
    wants: Vec<(String, Seen)>,
    /// Removed in the machine, and unchanged here since.
    gone: Vec<String>,
    /// Gone on both sides.
    forgotten: Vec<String>,
    /// Changed on both sides. This side stays.
    kept: Vec<String>,
    left_out: Vec<(String, &'static str)>,
}

impl Plan {
    fn of(dir: &Dir, notes: &Notes, there: &BTreeMap<String, Seen>) -> io::Result<Self> {
        let mut plan = Self::default();
        let mut bytes = 0u64;
        // Here two names that differ only in their capitals can be one file.
        let mut names: HashSet<String> = HashSet::new();
        for (path, now) in there {
            let known = notes.get(path);
            let first_of_its_name = names.insert(path.to_lowercase());
            if known.is_some_and(|both| both.there.as_ref() == Some(now)) {
                continue;
            }
            if parts(path).is_none() {
                plan.left_out
                    .push((path.clone(), "its name isn't allowed here"));
                continue;
            }
            if !first_of_its_name {
                plan.left_out.push((
                    path.clone(),
                    "another file has the same name in other capitals",
                ));
                continue;
            }
            let why = match (&now.kind, &now.leads) {
                (Kind::Link, Some(leads)) if stays(path, leads) => None,
                (Kind::Link, _) => Some("it is a link that leads outside the project"),
                (Kind::File, _) if now.size > LARGEST_FILE => Some("it is too large"),
                (Kind::File, _) if bytes.saturating_add(now.size) > MOST_BYTES => {
                    Some("there was already too much to copy")
                }
                (Kind::File, _) => None,
            };
            if let Some(why) = why {
                plan.left_out.push((path.clone(), why));
                continue;
            }
            if seen(dir, path)? != known.and_then(|both| both.here.clone()) {
                plan.kept.push(path.clone());
                continue;
            }
            bytes = bytes.saturating_add(now.size);
            plan.wants.push((path.clone(), now.clone()));
        }
        for (path, both) in notes {
            // One that never arrived there wasn't removed there.
            if there.contains_key(path) || both.there.is_none() || parts(path).is_none() {
                continue;
            }
            match seen(dir, path)? {
                None => plan.forgotten.push(path.clone()),
                now if now == both.here => plan.gone.push(path.clone()),
                Some(_) => plan.kept.push(path.clone()),
            }
        }
        Ok(plan)
    }
}

#[derive(Default)]
struct Unpacked {
    brought: Vec<(String, Both)>,
    /// Changed here while the files came. This side stays.
    kept: Vec<String>,
    left_out: Vec<(String, &'static str)>,
}

/// Writes what was asked for and nothing else, whatever the tar holds. `before` is how the files here were when that
/// was decided.
fn unpack(
    dir: &Dir,
    mut wants: BTreeMap<String, Seen>,
    before: &BTreeMap<String, Seen>,
    from: impl Read,
    done: &mut Unpacked,
) -> io::Result<()> {
    let mut left = MOST_BYTES;
    let mut tar = tar::Archive::new(from);
    for entry in tar.entries()? {
        let mut entry = entry?;
        let Some(path) = entry.path()?.to_str().map(str::to_owned) else {
            continue;
        };
        let Some(there) = wants.remove(&path) else {
            continue;
        };
        let Some((folder, name)) = folder_of(dir, &path)? else {
            done.left_out
                .push((path, "a folder of its path is something else here"));
            continue;
        };
        let new = format!(".misty-{}-{}", std::process::id(), done.brought.len());
        let wrote = match entry.header().entry_type() {
            tar::EntryType::Symlink if there.kind == Kind::Link => {
                let leads = entry
                    .link_name()?
                    .and_then(|leads| leads.to_str().map(str::to_owned));
                match leads.filter(|leads| stays(&path, leads)) {
                    Some(leads) => {
                        folder.symlink(leads, &new)?;
                        true
                    }
                    None => false,
                }
            }
            tar::EntryType::Regular if there.kind == Kind::File => {
                let most = LARGEST_FILE.min(left);
                let mut file =
                    folder.open_with(&new, OpenOptions::new().write(true).create_new(true))?;
                let copied = io::copy(&mut entry.by_ref().take(most.saturating_add(1)), &mut file);
                let count = match copied {
                    Ok(count) => count,
                    Err(error) => {
                        let _ = folder.remove_file(&new);
                        return Err(error);
                    }
                };
                // A file that only its owner can read stays that way.
                let had = match folder.symlink_metadata(name) {
                    Ok(had) if had.is_file() => had.mode() & 0o666,
                    _ => 0o644,
                };
                let mode = if there.runs {
                    had | ((had & 0o444) >> 2)
                } else {
                    had
                };
                file.set_permissions(cap_std::fs::Permissions::from_mode(mode))?;
                left = left.saturating_sub(count);
                if count > most {
                    folder.remove_file(&new)?;
                }
                count <= most
            }
            _ => false,
        };
        if !wrote {
            done.left_out.push((path, "it changed while it was copied"));
            continue;
        }
        if seen(dir, &path)?.as_ref() != before.get(&path) {
            folder.remove_file(&new)?;
            done.kept.push(path);
            continue;
        }
        if let Err(error) = folder.rename(&new, &folder, name) {
            let _ = folder.remove_file(&new);
            // Such as a folder that has the file's name.
            if error.kind() == io::ErrorKind::StorageFull {
                return Err(error);
            }
            done.left_out
                .push((path, "something else has its name here"));
            continue;
        }
        let here = seen(dir, &path)?;
        done.brought.push((
            path,
            Both {
                here,
                there: Some(there),
            },
        ));
    }
    // A tar ends with empty blocks that nobody asked for. They are read, or the tool would find nobody listening.
    io::copy(&mut tar.into_inner().take(1 << 20), &mut io::sink())?;
    done.left_out.extend(
        wants
            .into_keys()
            .map(|path| (path, "it was gone before it was copied")),
    );
    Ok(())
}

/// The folder a file goes in, made when it isn't there. A link on the way is never followed, not even one that stays.
fn folder_of<'a>(dir: &Dir, path: &'a str) -> io::Result<Option<(Dir, &'a str)>> {
    let Some(mut parts) = parts(path) else {
        return Ok(None);
    };
    let Some(name) = parts.pop() else {
        return Ok(None);
    };
    let mut at = dir.try_clone()?;
    for part in parts {
        match at.symlink_metadata(part) {
            Ok(found) if found.is_dir() => {}
            Ok(_) => return Ok(None),
            Err(error) if error.kind() == io::ErrorKind::NotFound => at.create_dir(part)?,
            Err(error) => return Err(error),
        }
        at = at.open_dir(part)?;
    }
    Ok(Some((at, name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(size: u64) -> Seen {
        Seen {
            kind: Kind::File,
            size,
            changed: 1,
            runs: false,
            leads: None,
        }
    }

    fn link(leads: &str) -> Seen {
        Seen {
            kind: Kind::Link,
            size: 0,
            changed: 0,
            runs: false,
            leads: Some(leads.to_owned()),
        }
    }

    fn folder() -> (tempfile::TempDir, Dir) {
        let folder = tempfile::tempdir().expect("a folder");
        let dir = Dir::open_ambient_dir(folder.path(), ambient_authority()).expect("open");
        (folder, dir)
    }

    fn tar_of(entries: &[(&str, tar::EntryType, &str)]) -> Vec<u8> {
        let mut out = Vec::new();
        for (path, kind, holds) in entries {
            // By hand, because the builder itself refuses some of these paths.
            let mut header = tar::Header::new_gnu();
            header.as_old_mut().name[..path.len()].copy_from_slice(path.as_bytes());
            header.set_entry_type(*kind);
            header.set_mode(0o644);
            let body = if kind.is_symlink() { "" } else { holds };
            if kind.is_symlink() {
                header.as_old_mut().linkname[..holds.len()].copy_from_slice(holds.as_bytes());
            }
            header.set_size(body.len() as u64);
            header.set_cksum();
            out.extend_from_slice(header.as_bytes());
            out.extend_from_slice(body.as_bytes());
            out.resize(out.len().next_multiple_of(512), 0);
        }
        out.resize(out.len() + 1024, 0);
        out
    }

    #[test]
    fn paths_that_leave_the_folder_or_touch_git_are_refused() {
        for fine in ["a", "src/main.rs", ".gitignore", ".github/ci.yml", "a b/c"] {
            assert!(parts(fine).is_some(), "{fine}");
        }
        for wrong in [
            "",
            "/etc/passwd",
            "../a",
            "a/../../b",
            "a//b",
            "./a",
            ".git/config",
            "sub/.GIT/hooks/pre-commit",
            ".git./config",
            "git~1/config",
            ".g\u{200c}it/config",
        ] {
            assert!(parts(wrong).is_none(), "{wrong}");
        }
    }

    #[test]
    fn a_link_may_only_lead_to_the_project() {
        for (path, leads) in [
            ("a", "b"),
            ("a/b", "../c"),
            ("a/b/c", "../../d/e"),
            ("a", "./b/c"),
        ] {
            assert!(stays(path, leads), "{path} -> {leads}");
        }
        for (path, leads) in [
            ("a", "/etc/passwd"),
            ("a", ".."),
            ("a/b", "../../c"),
            // `d` may be a link to a folder higher up.
            ("a/b", "d/../../c"),
            ("a", "b/../c"),
            ("a", ".git/config"),
            ("a", ""),
        ] {
            assert!(!stays(path, leads), "{path} -> {leads}");
        }
    }

    #[test]
    fn what_the_project_ignores_stays_out_unless_it_belongs_to_it() {
        let (folder, dir) = folder();
        let root = folder.path();
        for (path, holds) in [
            (".gitignore", "node_modules\ndist\n"),
            ("src/a.ts", "a"),
            ("node_modules/x/i.js", "x"),
            ("dist/kept.js", "k"),
            (".git/config", "secret"),
            ("deep/.git/config", "secret"),
        ] {
            let at = root.join(path);
            std::fs::create_dir_all(at.parent().expect("a folder")).expect("made");
            std::fs::write(at, holds).expect("written");
        }
        let more = [
            "dist/kept.js".to_owned(),
            ".git/config".to_owned(),
            "gone.txt".to_owned(),
        ];
        let here = look_here(root, &dir, more.iter()).expect("seen");
        let paths: Vec<&str> = here.keys().map(String::as_str).collect();
        assert_eq!(paths, [".gitignore", "dist/kept.js", "src/a.ts"]);
    }

    #[test]
    fn a_file_changed_on_both_sides_stays_as_it_is_here() {
        let (folder, dir) = folder();
        std::fs::write(folder.path().join("same.txt"), "one").expect("written");
        std::fs::write(folder.path().join("both.txt"), "one").expect("written");
        std::fs::write(folder.path().join("removed.txt"), "one").expect("written");
        let here = |path: &str| seen(&dir, path).expect("seen");
        let notes = Notes::from([
            (
                "same.txt".to_owned(),
                Both {
                    here: here("same.txt"),
                    there: Some(file(3)),
                },
            ),
            (
                "both.txt".to_owned(),
                Both {
                    here: here("both.txt"),
                    there: Some(file(3)),
                },
            ),
            (
                "removed.txt".to_owned(),
                Both {
                    here: here("removed.txt"),
                    there: Some(file(3)),
                },
            ),
        ]);
        std::fs::write(folder.path().join("both.txt"), "the owner's").expect("written");
        let there = BTreeMap::from([
            ("same.txt".to_owned(), file(9)),
            ("both.txt".to_owned(), file(9)),
            ("new.txt".to_owned(), file(1)),
            ("NEW.txt".to_owned(), file(1)),
            ("out".to_owned(), link("../..")),
        ]);
        let plan = Plan::of(&dir, &notes, &there).expect("planned");
        let wants: Vec<&str> = plan.wants.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(wants, ["NEW.txt", "same.txt"]);
        assert_eq!(plan.kept, ["both.txt"]);
        assert_eq!(plan.gone, ["removed.txt"]);
        let left_out: Vec<&str> = plan
            .left_out
            .iter()
            .map(|(path, _)| path.as_str())
            .collect();
        assert_eq!(left_out, ["new.txt", "out"]);
    }

    #[test]
    fn only_what_was_asked_for_is_written_and_never_through_a_link() {
        let (folder, dir) = folder();
        let outside = tempfile::tempdir().expect("another folder");
        std::os::unix::fs::symlink(outside.path(), folder.path().join("linked")).expect("linked");
        let wants = BTreeMap::from([
            ("src/new.txt".to_owned(), file(3)),
            ("linked/in.txt".to_owned(), file(3)),
            ("turned".to_owned(), file(3)),
            ("late.txt".to_owned(), file(3)),
        ]);
        let tar = tar_of(&[
            ("src/new.txt", tar::EntryType::Regular, "new"),
            ("linked/in.txt", tar::EntryType::Regular, "bad"),
            ("not-asked.txt", tar::EntryType::Regular, "bad"),
            // It was made here while the files came.
            ("late.txt", tar::EntryType::Regular, "bad"),
            ("../escaped.txt", tar::EntryType::Regular, "bad"),
            // It was listed as a file.
            ("turned", tar::EntryType::Symlink, "/etc/passwd"),
        ]);
        let mut done = Unpacked::default();
        std::fs::write(folder.path().join("late.txt"), "the owner's").expect("written");
        unpack(&dir, wants, &BTreeMap::new(), tar.as_slice(), &mut done).expect("unpacked");
        let brought: Vec<&str> = done.brought.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(brought, ["src/new.txt"]);
        assert_eq!(done.left_out.len(), 2);
        assert_eq!(done.kept, ["late.txt"]);
        assert_eq!(
            std::fs::read(folder.path().join("src/new.txt")).expect("read"),
            b"new"
        );
        assert!(!folder.path().join("not-asked.txt").exists());
        assert!(!folder.path().join("turned").exists());
        assert_eq!(std::fs::read_dir(outside.path()).expect("read").count(), 0);
        assert!(
            !folder
                .path()
                .parent()
                .expect("above")
                .join("escaped.txt")
                .exists()
        );
    }

    #[test]
    fn what_is_packed_starts_with_what_to_remove() {
        let (folder, dir) = folder();
        std::fs::write(folder.path().join("a.txt"), "hello").expect("written");
        let now = seen(&dir, "a.txt").expect("seen").expect("there");
        let (send, mut said) = mpsc::channel(64);
        pack(
            &dir,
            &[("a.txt".to_owned(), now)],
            &["old.txt".to_owned()],
            Parts(send),
        )
        .expect("packed");
        let mut all = Vec::new();
        while let Ok(part) = said.try_recv() {
            all.extend(part);
        }
        assert_eq!(all[..8], 7u64.to_be_bytes());
        assert_eq!(&all[8..15], b"old.txt");
        let mut tar = tar::Archive::new(&all[15..]);
        let mut entries = tar.entries().expect("a tar");
        let mut first = entries.next().expect("one").expect("whole");
        let mut holds = String::new();
        first.read_to_string(&mut holds).expect("read");
        assert_eq!(holds, "hello");
    }
}
