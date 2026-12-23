//! The rest of the agent file tools: `files.stat` gives an item's content hash (BLAKE3) and
//! revision, which a change must name; `files.read` reads a part of a file by bytes or by lines;
//! `files.glob` and `files.grep` find by pattern and by what files say; `files.write` writes a whole
//! file or a byte range and never clobbers anything. A write stages its bytes beside the target
//! (`.misty-<id>.part`), checks the precondition again just before it commits, moves the bytes it
//! replaces as a version first (`files::versions`, the Trash only for a file too big to keep), and
//! when the name is taken lands under `name (agent conflict 1)` instead. `files.history` lists what agents changed at a path and `files.restore` brings back the
//! bytes a change replaced.
use std::{
    ffi::OsString,
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant, UNIX_EPOCH},
};

use ::files::{
    disk::{fs_disk, place, walk, ItemKind},
    Access,
};
use base64::Engine;
use serde_json::{json, Value};
use tauri::AppHandle;

use super::{admit, optional, text};
use crate::files::{agent_authorize, agent_reach::ClosedFolders, display_name, failed, gated};

const READ_DEFAULT: u64 = 64 * 1024;
const READ_MOST: u64 = 1024 * 1024;
const LINES_DEFAULT: u64 = 2000;
const WRITE_MOST: usize = 64 * 1024 * 1024;
const VISIT_MOST: usize = 100_000;
const GLOB_MOST: usize = 1000;
const GREP_MOST: usize = 200;
const GREP_FILE_MOST: u64 = 10 * 1024 * 1024;
const GREP_TIME: Duration = Duration::from_secs(20);
const LINE_SHOWN: usize = 500;

fn hex_hash(reader: &mut dyn Read) -> std::io::Result<String> {
    let mut hasher = blake3::Hasher::new();
    std::io::copy(reader, &mut hasher)?;
    Ok(hasher.finalize().to_hex().to_string())
}

pub(super) fn placeholder(meta: &fs_disk::Metadata) -> bool {
    ::files::disk::placeholder(meta)
}

fn nanos(meta: &fs_disk::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0)
}

pub(super) struct State {
    kind: &'static str,
    size: u64,
    content_hash: Option<String>,
    revision: String,
}

impl State {
    fn json(&self, path: &Path) -> Value {
        json!({
            "path": path.display().to_string(),
            "kind": self.kind,
            "size": self.size,
            "contentHash": self.content_hash,
            "revision": self.revision,
        })
    }
}

/// What a file holds now, hashed as each change an agent makes is noted. None when it isn't there.
pub(in crate::files) fn content_hash(path: &Path) -> Result<Option<Option<String>>, String> {
    Ok(state_of(path)?.map(|state| state.content_hash))
}

pub(super) fn state_of(path: &Path) -> Result<Option<State>, String> {
    let meta = match fs_disk::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failed(path, error)),
    };
    let revision = format!("{}:{}", meta.len(), nanos(&meta));
    if meta.file_type().is_symlink() {
        let target = fs_disk::read_link(path).map_err(|error| failed(path, error))?;
        let hash = blake3::hash(target.to_string_lossy().as_bytes())
            .to_hex()
            .to_string();
        return Ok(Some(State {
            kind: "symlink",
            size: meta.len(),
            content_hash: Some(hash),
            revision,
        }));
    }
    if meta.is_dir() {
        let opened = gated::dir(path, Access::Read, walk::WalkFor::Agent)
            .map_err(|error| failed(path, error))?;
        let mut items = opened.read_dir().map_err(|error| failed(path, error))?;
        items.sort_by(|a, b| a.name.cmp(&b.name));
        let mut hasher = blake3::Hasher::new();
        for item in items {
            let modified = item
                .modified
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0);
            hasher.update(item.name.to_string_lossy().as_bytes());
            hasher.update(format!("\0{:?}\0{}\0{modified}\n", item.kind, item.len).as_bytes());
        }
        return Ok(Some(State {
            kind: "folder",
            size: 0,
            content_hash: Some(hasher.finalize().to_hex().to_string()),
            revision,
        }));
    }
    let content_hash = if placeholder(&meta) {
        None
    } else {
        let mut file = gated::open_read_for(path, walk::WalkFor::Agent)
            .map_err(|error| failed(path, error))?;
        Some(hex_hash(&mut file).map_err(|error| failed(path, error))?)
    };
    Ok(Some(State {
        kind: "file",
        size: meta.len(),
        content_hash,
        revision,
    }))
}

pub(super) fn stat(input: &Value) -> Result<Value, String> {
    let path = admit(text(input, "path")?, Access::Read)?;
    match state_of(&path)? {
        Some(state) => Ok(state.json(&path)),
        None => Ok(json!({ "path": path.display().to_string(), "kind": "absent" })),
    }
}

fn looks_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8192).any(|byte| *byte == 0) || std::str::from_utf8(bytes).is_err()
}

fn shown(bytes: &[u8]) -> (String, &'static str) {
    if looks_binary(bytes) {
        (
            base64::engine::general_purpose::STANDARD.encode(bytes),
            "base64",
        )
    } else {
        (String::from_utf8_lossy(bytes).into_owned(), "utf8")
    }
}

pub(super) fn read(input: &Value) -> Result<Value, String> {
    let path = admit(text(input, "path")?, Access::Read)?;
    let name = display_name(&path);
    let meta = fs_disk::metadata(&path).map_err(|error| failed(&path, error))?;
    if meta.is_dir() {
        return Err(format!("{name} is a folder: list it with files.list."));
    }
    if placeholder(&meta) {
        return Err(format!(
            "{name} is only in the cloud, not on this device, so it wasn't downloaded to read."
        ));
    }
    let most = input["maxBytes"]
        .as_u64()
        .unwrap_or(READ_DEFAULT)
        .clamp(1, READ_MOST);
    let mut file =
        gated::open_read_for(&path, walk::WalkFor::Agent).map_err(|error| failed(&path, error))?;
    if let Some(start_line) = input["startLine"].as_u64() {
        let count = input["lineCount"]
            .as_u64()
            .unwrap_or(LINES_DEFAULT)
            .clamp(1, LINES_DEFAULT);
        let mut reader = BufReader::new(file);
        let (mut line_no, mut taken, mut out) = (1u64, 0u64, Vec::new());
        let mut offset = 0u64;
        let mut line = Vec::new();
        loop {
            line.clear();
            let read = reader
                .read_until(b'\n', &mut line)
                .map_err(|error| failed(&path, error))?;
            if read == 0 {
                let (text, encoding) = shown(&out);
                return Ok(json!({
                    "path": path.display().to_string(), "text": text, "encoding": encoding,
                    "startLine": start_line, "nextLine": null, "eof": true, "size": meta.len(),
                }));
            }
            if line_no >= start_line {
                if out.len() as u64 + read as u64 > most {
                    if out.is_empty() {
                        return Ok(json!({
                            "path": path.display().to_string(), "text": "", "encoding": "utf8",
                            "startLine": start_line, "nextLine": null, "nextOffset": offset,
                            "eof": false, "truncated": true, "size": meta.len(),
                        }));
                    }
                    break;
                }
                out.extend_from_slice(&line);
                taken += 1;
                if taken >= count {
                    line_no += 1;
                    break;
                }
            }
            offset += read as u64;
            line_no += 1;
        }
        let eof = reader
            .fill_buf()
            .map(|rest| rest.is_empty())
            .unwrap_or(true);
        let (text, encoding) = shown(&out);
        return Ok(json!({
            "path": path.display().to_string(), "text": text, "encoding": encoding,
            "startLine": start_line, "nextLine": if eof { Value::Null } else { json!(line_no) },
            "eof": eof, "truncated": !eof, "size": meta.len(),
        }));
    }
    let offset = input["offset"].as_u64().unwrap_or(0).min(meta.len());
    let length = input["length"].as_u64().unwrap_or(most).clamp(1, most);
    file.seek(SeekFrom::Start(offset))
        .map_err(|error| failed(&path, error))?;
    let mut bytes = Vec::new();
    file.take(length)
        .read_to_end(&mut bytes)
        .map_err(|error| failed(&path, error))?;
    let next = offset + bytes.len() as u64;
    let eof = next >= meta.len();
    let (text, encoding) = shown(&bytes);
    Ok(json!({
        "path": path.display().to_string(), "text": text, "encoding": encoding,
        "offset": offset, "nextOffset": if eof { Value::Null } else { json!(next) },
        "eof": eof, "truncated": !eof, "size": meta.len(),
    }))
}

fn matcher(root: &Path, patterns: &[&str]) -> Result<ignore::gitignore::Gitignore, String> {
    let mut builder = ignore::gitignore::GitignoreBuilder::new(root);
    for pattern in patterns {
        builder
            .add_line(None, pattern)
            .map_err(|error| format!("That pattern doesn't read: {error}"))?;
    }
    builder
        .build()
        .map_err(|error| format!("That pattern doesn't read: {error}"))
}

fn gitignored(root: &Path) -> Option<ignore::gitignore::Gitignore> {
    let (rules, _) = ignore::gitignore::Gitignore::new(root.join(".gitignore"));
    (!rules.is_empty()).then_some(rules)
}

fn heavy(name: &str) -> bool {
    matches!(
        name,
        "node_modules" | ".git" | "target" | ".venv" | "__pycache__"
    )
}

struct Visit {
    hidden: bool,
    rules: Option<ignore::gitignore::Gitignore>,
    seen: usize,
    complete: bool,
    closed: ClosedFolders,
}

impl Visit {
    fn step(&mut self, step: &walk::WalkStep<'_>) -> Option<walk::WalkFlow> {
        self.seen += 1;
        if self.seen > VISIT_MOST {
            self.complete = false;
            return Some(walk::WalkFlow::Stop);
        }
        let name = step.item.name.to_string_lossy();
        let folder = step.item.kind == ItemKind::Dir;
        if folder && self.closed.hold(step.dir, &step.item.name) {
            return Some(walk::WalkFlow::SkipDir);
        }
        if (!self.hidden && name.starts_with('.')) || (folder && heavy(&name)) {
            return Some(if folder {
                walk::WalkFlow::SkipDir
            } else {
                walk::WalkFlow::Continue
            });
        }
        if let Some(rules) = &self.rules {
            if rules.matched(step.relative, folder).is_ignore() {
                return Some(if folder {
                    walk::WalkFlow::SkipDir
                } else {
                    walk::WalkFlow::Continue
                });
            }
        }
        None
    }
}

fn relative_text(path: &Path) -> String {
    path.components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

pub(super) fn glob(input: &Value) -> Result<Value, String> {
    let pattern = text(input, "pattern")?;
    let root = admit(text(input, "path")?, Access::Read)?;
    let wanted = matcher(&root, &[pattern])?;
    let limit = input["limit"]
        .as_u64()
        .unwrap_or(500)
        .clamp(1, GLOB_MOST as u64) as usize;
    let mut visit = Visit {
        hidden: input["hidden"].as_bool().unwrap_or(true),
        rules: if input["gitignore"].as_bool() == Some(false) {
            None
        } else {
            gitignored(&root)
        },
        seen: 0,
        complete: true,
        closed: agent_authorize::closed_folders()?,
    };
    let mut found = Vec::new();
    walk::walk(&root, Access::Read, walk::WalkFor::Agent, &mut |step| {
        if let Some(flow) = visit.step(&step) {
            return Ok(flow);
        }
        let folder = step.item.kind == ItemKind::Dir;
        if wanted.matched(step.relative, folder).is_ignore() {
            found.push(json!({ "path": relative_text(step.relative), "kind": if folder { "folder" } else { "file" } }));
            if found.len() >= limit {
                visit.complete = false;
                return Ok(walk::WalkFlow::Stop);
            }
        }
        Ok(walk::WalkFlow::Continue)
    })
    .map_err(|error| failed(&root, error))?;
    Ok(json!({
        "root": root.display().to_string(),
        "matches": found,
        "complete": visit.complete,
    }))
}

pub(super) fn grep(input: &Value) -> Result<Value, String> {
    let pattern = text(input, "pattern")?;
    let root = admit(text(input, "path")?, Access::Read)?;
    let literal = input["literal"].as_bool() == Some(true);
    let source = if literal {
        regex::escape(pattern)
    } else {
        pattern.to_owned()
    };
    let wanted = regex::RegexBuilder::new(&source)
        .case_insensitive(input["caseInsensitive"].as_bool() == Some(true))
        .size_limit(1 << 20)
        .build()
        .map_err(|error| format!("That pattern doesn't read: {error}"))?;
    let only = optional(input, "glob")
        .map(|glob| matcher(&root, &[glob]))
        .transpose()?;
    let limit = input["limit"]
        .as_u64()
        .unwrap_or(100)
        .clamp(1, GREP_MOST as u64) as usize;
    let started = Instant::now();
    let mut visit = Visit {
        hidden: input["hidden"].as_bool().unwrap_or(false),
        rules: gitignored(&root),
        seen: 0,
        complete: true,
        closed: agent_authorize::closed_folders()?,
    };
    let single = fs_disk::metadata(&root)
        .map(|meta| meta.is_file())
        .unwrap_or(false);
    let mut found = Vec::new();
    let search = |path: &Path, shown_as: String, found: &mut Vec<Value>| -> bool {
        let Ok(file) = gated::open_read_for(path, walk::WalkFor::Agent) else {
            return true;
        };
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        let mut number = 0u64;
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => return true,
                Ok(_) => {}
            }
            number += 1;
            if number == 1 && line.iter().take(8192).any(|byte| *byte == 0) {
                return true;
            }
            let text = String::from_utf8_lossy(&line);
            if wanted.is_match(&text) {
                let mut shown: String = text.trim_end().chars().take(LINE_SHOWN).collect();
                if text.len() > LINE_SHOWN {
                    shown.push('…');
                }
                found.push(json!({ "path": shown_as, "line": number, "text": shown }));
                if found.len() >= limit {
                    return false;
                }
            }
        }
    };
    if single {
        search(&root, display_name(&root), &mut found);
    } else {
        walk::walk(&root, Access::Read, walk::WalkFor::Agent, &mut |step| {
            if let Some(flow) = visit.step(&step) {
                return Ok(flow);
            }
            if started.elapsed() > GREP_TIME {
                visit.complete = false;
                return Ok(walk::WalkFlow::Stop);
            }
            if step.item.kind != ItemKind::File || step.item.len > GREP_FILE_MOST {
                return Ok(walk::WalkFlow::Continue);
            }
            if let Some(only) = &only {
                if !only.matched(step.relative, false).is_ignore() {
                    return Ok(walk::WalkFlow::Continue);
                }
            }
            let path = step.dir.path().join(&step.item.name);
            if !search(&path, relative_text(step.relative), &mut found) {
                visit.complete = false;
                return Ok(walk::WalkFlow::Stop);
            }
            Ok(walk::WalkFlow::Continue)
        })
        .map_err(|error| failed(&root, error))?;
    }
    Ok(json!({
        "root": root.display().to_string(),
        "matches": found,
        "complete": visit.complete,
    }))
}

pub(super) fn conflict_names(name: &str) -> impl Iterator<Item = String> + '_ {
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if dot > 0 => (&name[..dot], &name[dot..]),
        _ => (name, ""),
    };
    (1..).map(move |n| format!("{stem} (agent conflict {n}){extension}"))
}

fn stale(path: &Path, state: Option<&State>) -> String {
    let now = match state {
        Some(state) => state.json(path).to_string(),
        None => json!({ "path": path.display().to_string(), "kind": "absent" }).to_string(),
    };
    format!(
        "stale: {} changed since you read it. Read it again, then decide. Now: {now}",
        display_name(path)
    )
}

fn matches_expected(state: &State, expect: &Value) -> bool {
    let hash = expect["contentHash"].as_str();
    let revision = expect["revision"].as_str();
    if hash.is_none() && revision.is_none() {
        return false;
    }
    hash.is_none_or(|hash| state.content_hash.as_deref() == Some(hash))
        && revision.is_none_or(|revision| state.revision == revision)
}

fn decode(input: &Value) -> Result<Vec<u8>, String> {
    let content = input["content"]
        .as_str()
        .ok_or("Say content: the text to write, or base64 with encoding \"base64\".")?;
    let bytes = if input["encoding"].as_str() == Some("base64") {
        base64::engine::general_purpose::STANDARD
            .decode(content)
            .map_err(|error| format!("That content isn't base64: {error}"))?
    } else {
        content.as_bytes().to_vec()
    };
    if bytes.len() > WRITE_MOST {
        return Err("One write carries at most 64 MB.".into());
    }
    Ok(bytes)
}

fn staged_name() -> OsString {
    OsString::from(format!(".misty-{}.part", uuid::Uuid::new_v4().simple()))
}

pub(super) fn write(app: &AppHandle, input: &Value) -> Result<Value, String> {
    write_attaching(input, || crate::files::trash::attach(app))
}

fn write_attaching(input: &Value, attach: impl FnOnce()) -> Result<Value, String> {
    let path = admit(text(input, "path")?, Access::Write)?;
    let bytes = decode(input)?;
    let offset = input["offset"].as_u64();
    let before = state_of(&path)?;
    if let Some(state) = &before {
        if state.kind != "file" {
            return Err(format!(
                "{} isn't a file, so it can't be written.",
                display_name(&path)
            ));
        }
        if !matches_expected(state, &input["expect"]) {
            return Err(if input["expect"].is_object() {
                stale(&path, Some(state))
            } else {
                format!(
                    "{} is already there. To change it, call files.stat and pass its contentHash as expect.contentHash. Now: {}",
                    display_name(&path),
                    state.json(&path)
                )
            });
        }
        if state.content_hash.is_none() && offset.is_some() {
            return Err(
                "That file is only in the cloud, so a part of it can't be rewritten.".into(),
            );
        }
    } else if offset.is_some() {
        return Err(format!(
            "{} isn't there, so there is no byte to write at.",
            display_name(&path)
        ));
    }
    let (folder, name) = gated::parent_for(&path, Access::Write, walk::WalkFor::Agent)
        .map_err(|error| failed(&path, error))?;
    let part = staged_name();
    let staged = (|| -> std::io::Result<()> {
        match offset {
            Some(offset) => {
                place::clone_or_copy_new(&folder, &name, &folder, &part)?;
                let mut file = folder.open_write(&part)?;
                let length = file.metadata()?.len();
                if offset > length {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "That offset is past the end of the file.",
                    ));
                }
                file.seek(SeekFrom::Start(offset))?;
                file.write_all(&bytes)?;
                file.sync_all()
            }
            None => {
                let mut file = folder.create_file(&part)?;
                file.write_all(&bytes)?;
                file.sync_all()
            }
        }
    })();
    if let Err(error) = staged {
        let _ = folder.remove_file(&part);
        return Err(failed(&path, error));
    }
    let now = state_of(&path)?;
    let unchanged = match (&before, &now) {
        (None, None) => true,
        (Some(a), Some(b)) => a.revision == b.revision,
        _ => false,
    };
    if !unchanged && before.is_some() {
        let _ = folder.remove_file(&part);
        return Err(stale(&path, now.as_ref()));
    }
    if let Some(caller) = agent_authorize::caller() {
        if let Err(reason) = agent_authorize::decide(&caller, &path, Access::Write) {
            let _ = folder.remove_file(&part);
            return Err(reason);
        }
    }
    let mut replaced = None;
    let mut kept_as_version = false;
    if before.is_some() {
        if let Some(version) = crate::files::versions::keep(&path, "agent") {
            replaced = Some(format!("version:{version}"));
            kept_as_version = true;
        } else {
            attach();
            let (trashed, failures) = crate::files::trash::trash_paths(std::slice::from_ref(&path));
            if let Some(failure) = failures.into_iter().next() {
                let _ = folder.remove_file(&part);
                return Err(failure.error);
            }
            replaced = trashed.into_iter().next().map(|item| item.id);
        }
    }
    let wanted = name.to_string_lossy().into_owned();
    let mut landed = None;
    let mut conflict = false;
    if kept_as_version {
        // In one step, so a failure leaves the old file where it was.
        if let Err(error) = place::replace_with(&folder, &part, &folder, &name) {
            let _ = folder.remove_file(&part);
            return Err(failed(&path, error));
        }
        landed = Some(folder.path().join(&name));
    }
    for candidate in std::iter::once(wanted.clone())
        .chain(conflict_names(&wanted))
        .take(if landed.is_some() { 0 } else { 1000 })
    {
        let candidate = OsString::from(candidate);
        match place::rename_new(&folder, &part, &folder, &candidate) {
            Ok(()) => {
                landed = Some(folder.path().join(&candidate));
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => conflict = true,
            Err(error) => {
                let _ = folder.remove_file(&part);
                return Err(failed(&path, error));
            }
        }
    }
    let Some(landed) = landed else {
        let _ = folder.remove_file(&part);
        return Err("Every name like this one is taken.".into());
    };
    ::files::quarantine::mark_from_agent(&landed);
    let after = state_of(&landed)?.ok_or("The written file went missing.")?;
    if let Some(caller) = agent_authorize::caller() {
        agent_authorize::record(
            &caller,
            &agent_authorize::Entry {
                grant: None,
                op: "files.write",
                path: &landed,
                result: "ok",
                reason: None,
                content_hash: after.content_hash.as_deref(),
                replaced: replaced.as_deref(),
                bytes: Some(after.size),
            },
        )?;
    }
    Ok(json!({
        "requested": path.display().to_string(),
        "conflict": conflict,
        "replacedToTrash": replaced.is_some() && !kept_as_version,
        "keptAsVersion": kept_as_version,
        "state": after.json(&landed),
    }))
}

pub(super) fn history(app: &AppHandle, input: &Value) -> Result<Value, String> {
    let path = admit(text(input, "path")?, Access::Read)?;
    let rows = agent_authorize::history(app, Some(&path.to_string_lossy()), None, true, 50)?;
    let changes: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            json!({
                "at": row.at, "agentId": row.agent_id, "op": row.op,
                "contentHash": row.content_hash, "replaced": row.replaced, "bytes": row.bytes,
            })
        })
        .collect();
    Ok(json!({
        "path": path.display().to_string(),
        "changes": changes,
        "versions": crate::files::versions::agent_versions(&path),
    }))
}

pub(super) fn restore(app: &AppHandle, input: &Value) -> Result<Value, String> {
    let path = admit(text(input, "path")?, Access::Write)?;
    if let Some(version) = input["version"].as_i64() {
        crate::files::versions::restore(&path, version, "agent")?;
        return Ok(json!({ "restored": [path.display().to_string()], "keptAsVersion": true }));
    }
    let replaced = text(input, "replaced")?.to_owned();
    if let Some(version) = replaced
        .strip_prefix("version:")
        .and_then(|id| id.parse::<i64>().ok())
    {
        let known = agent_authorize::history(app, Some(&path.to_string_lossy()), None, true, 200)?
            .into_iter()
            .any(|row| row.replaced.as_deref() == Some(replaced.as_str()));
        if !known {
            return Err("That isn't a change files.history lists for this path.".into());
        }
        crate::files::versions::restore(&path, version, "agent")?;
        return Ok(json!({ "restored": [path.display().to_string()], "keptAsVersion": true }));
    }
    let known = agent_authorize::history(app, Some(&path.to_string_lossy()), None, true, 200)?
        .into_iter()
        .any(|row| row.replaced.as_deref() == Some(replaced.as_str()));
    if !known {
        return Err("That isn't a change files.history lists for this path.".into());
    }
    crate::files::trash::attach(app);
    let mut set_aside = None;
    if fs_disk::symlink_metadata(&path).is_ok() {
        let (trashed, failures) = crate::files::trash::trash_paths(std::slice::from_ref(&path));
        if let Some(failure) = failures.into_iter().next() {
            return Err(failure.error);
        }
        set_aside = trashed.into_iter().next().map(|item| item.id);
    }
    let (result, _) = crate::files::trash::put_back_ids(&[replaced]);
    if let Some(failure) = result.failed.first() {
        return Err(failure.error.clone());
    }
    let back: Vec<PathBuf> = result.created.iter().map(PathBuf::from).collect();
    if let Some(caller) = agent_authorize::caller() {
        let state = back
            .first()
            .and_then(|first| state_of(first).ok().flatten());
        agent_authorize::record(
            &caller,
            &agent_authorize::Entry {
                grant: None,
                op: "files.restore",
                path: back.first().map(PathBuf::as_path).unwrap_or(&path),
                result: "ok",
                reason: None,
                content_hash: state
                    .as_ref()
                    .and_then(|state| state.content_hash.as_deref()),
                replaced: set_aside.as_deref(),
                bytes: state.as_ref().map(|state| state.size),
            },
        )?;
    }
    Ok(json!({ "restored": result.created, "setAsideToTrash": set_aside.is_some() }))
}

#[cfg(test)]
#[path = "agent_tools_more_tests.rs"]
mod agent_tools_more_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conflict_names_keep_the_extension() {
        let mut names = conflict_names("notes.md");
        assert_eq!(names.next().unwrap(), "notes (agent conflict 1).md");
        assert_eq!(names.next().unwrap(), "notes (agent conflict 2).md");
        assert_eq!(
            conflict_names("Makefile").next().unwrap(),
            "Makefile (agent conflict 1)"
        );
        assert_eq!(
            conflict_names(".env").next().unwrap(),
            ".env (agent conflict 1)"
        );
        assert_eq!(
            conflict_names("archive.tar.gz").next().unwrap(),
            "archive.tar (agent conflict 1).gz"
        );
    }

    #[test]
    fn a_change_must_name_what_it_read() {
        let state = State {
            kind: "file",
            size: 3,
            content_hash: Some("abc".into()),
            revision: "3:1".into(),
        };
        assert!(!matches_expected(&state, &json!({})));
        assert!(matches_expected(&state, &json!({ "contentHash": "abc" })));
        assert!(!matches_expected(&state, &json!({ "contentHash": "abd" })));
        assert!(matches_expected(&state, &json!({ "revision": "3:1" })));
        assert!(!matches_expected(
            &state,
            &json!({ "contentHash": "abc", "revision": "4:1" })
        ));
    }
}
