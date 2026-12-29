//! Looking at one item, and giving a file new words.
use std::{
    ffi::OsString,
    fs::{File, Metadata},
    io::{self, Read},
    path::Path,
    time::UNIX_EPOCH,
};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::{display_name, failed, make_folders, shown};
use crate::files::{
    disk::{gated, placeholder, walk, CheckedDir, ItemKind, WalkFlow, WalkFor},
    quarantine::mark_from_agent,
    staged::Staged,
    versions, Access,
};

/// The largest file a tool opens or writes.
pub const READ_MOST: u64 = 50 * 1024 * 1024;
const LIST_MOST: usize = 5_000;

pub(super) fn parent(path: &Path, access: Access) -> Result<(CheckedDir, OsString), String> {
    gated::parent_for(path, access, WalkFor::Agent).map_err(|error| failed(path, &error))
}

fn about(path: &Path) -> Result<Metadata, String> {
    let (folder, name) = parent(path, Access::Read)?;
    folder.metadata(&name).map_err(|error| failed(path, &error))
}

fn size_text(bytes: u64) -> String {
    let mut size = bytes as f64;
    for unit in ["bytes", "KB", "MB"] {
        if size < 1024.0 {
            return match unit {
                "bytes" => format!("{bytes} bytes"),
                _ => format!("{size:.1} {unit}"),
            };
        }
        size /= 1024.0;
    }
    format!("{size:.1} GB")
}

/// A file as it is now, no larger than `most`.
fn whole(path: &Path, most: u64) -> Result<(Vec<u8>, Metadata), String> {
    let name = display_name(path);
    let (folder, item) = parent(path, Access::Read)?;
    let found = folder
        .metadata(&item)
        .map_err(|error| failed(path, &error))?;
    if found.is_dir() {
        return Err(format!("{name} is a folder, not a file."));
    }
    if placeholder(&found) {
        return Err(format!(
            "{name} is only in the cloud, not on this computer, so it wasn't downloaded to open it."
        ));
    }
    let file = folder
        .open_file(&item)
        .map_err(|error| failed(path, &error))?;
    let meta = file.metadata().map_err(|error| failed(path, &error))?;
    let too_big = |size: u64| {
        format!(
            "{name} is {}, over the limit of {} MB for opening a file at once.",
            size_text(size),
            most / (1024 * 1024)
        )
    };
    if meta.len() > most {
        return Err(too_big(meta.len()));
    }
    let mut bytes = Vec::new();
    file.take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| failed(path, &error))?;
    if bytes.len() as u64 > most {
        return Err(too_big(bytes.len() as u64));
    }
    Ok((bytes, meta))
}

pub fn read_bytes(path: &Path, most: u64) -> Result<Vec<u8>, String> {
    whole(path, most).map(|(bytes, _)| bytes)
}

/// What a file without words in it is, by its name.
fn kind_of(path: &Path) -> &'static str {
    let ending = path
        .extension()
        .map(|ending| ending.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ending.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "tif" | "tiff" | "bmp" | "ico" => {
            "a picture"
        }
        "mp3" | "m4a" | "wav" | "aac" | "flac" | "ogg" => "a recording",
        "mp4" | "mov" | "m4v" | "webm" | "avi" | "mkv" => "a video",
        "pdf" => "a PDF",
        "zip" | "gz" | "tgz" | "7z" | "rar" | "tar" | "dmg" => "an archive",
        "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "pages" | "numbers" | "key" => {
            "an office document"
        }
        _ => "not text",
    }
}

fn words(path: &Path, bytes: Vec<u8>) -> Result<String, String> {
    let size = bytes.len() as u64;
    let binary = bytes.iter().take(8192).any(|byte| *byte == 0);
    match String::from_utf8(bytes) {
        Ok(text) if !binary => Ok(text),
        _ => Err(format!(
            "{} can't be read as text: it is {} ({}). Nothing is wrong with the file.",
            display_name(path),
            kind_of(path),
            size_text(size)
        )),
    }
}

pub fn read_text(path: &Path, most: u64) -> Result<String, String> {
    words(path, read_bytes(path, most)?)
}

pub(super) fn read(path: &Path) -> Result<Value, String> {
    Ok(json!({ "path": shown(path), "content": read_text(path, READ_MOST)? }))
}

pub(super) fn list(path: &Path) -> Result<Value, String> {
    let (mut entries, mut more) = (Vec::new(), false);
    walk::walk(path, Access::Read, WalkFor::Agent, &mut |step| {
        if entries.len() >= LIST_MOST {
            more = true;
            return Ok(WalkFlow::Stop);
        }
        entries.push((
            step.item.kind == ItemKind::Dir,
            step.item.name.to_string_lossy().into_owned(),
        ));
        Ok(WalkFlow::SkipDir)
    })
    .map_err(|error| failed(path, &error))?;
    entries.sort_by_key(|(folder, name)| (!folder, name.to_lowercase()));
    let entries: Vec<Value> = entries
        .into_iter()
        .map(|(folder, name)| json!({ "name": name, "is_dir": folder }))
        .collect();
    Ok(json!({ "path": shown(path), "entries": entries, "more": more }))
}

fn kind(meta: &Metadata) -> &'static str {
    if meta.is_dir() {
        "directory"
    } else if meta.is_file() {
        "file"
    } else {
        "other"
    }
}

pub(super) fn info(path: &Path) -> Result<Value, String> {
    let meta = about(path)?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map(|since| since.as_millis() as u64);
    Ok(json!({
        "path": shown(path),
        "name": display_name(path),
        "kind": kind(&meta),
        "size": meta.len(),
        "readonly": meta.permissions().readonly(),
        "modifiedMs": modified,
    }))
}

fn sha256_of(file: File) -> Option<String> {
    let mut hasher = Sha256::new();
    let mut file = io::BufReader::with_capacity(256 * 1024, file);
    loop {
        let read = io::BufRead::fill_buf(&mut file).ok()?;
        if read.is_empty() {
            return Some(hex::encode(hasher.finalize()));
        }
        hasher.update(read);
        let read = read.len();
        io::BufRead::consume(&mut file, read);
    }
}

pub(super) fn stat(path: &Path) -> Result<Value, String> {
    let (folder, name) = parent(path, Access::Read)?;
    let meta = folder
        .metadata(&name)
        .map_err(|error| failed(path, &error))?;
    let hashed = meta.is_file() && meta.len() <= READ_MOST && !placeholder(&meta);
    let sha256 = hashed
        .then(|| folder.open_file(&name).ok().and_then(sha256_of))
        .flatten();
    Ok(json!({
        "path": shown(path),
        "kind": kind(&meta),
        "size": meta.len(),
        "sha256": sha256,
    }))
}

/// Whether two looks at a name saw the same file with the same bytes in it.
fn unchanged(before: &Metadata, now: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (before.ino(), before.dev()) != (now.ino(), now.dev()) {
            return false;
        }
    }
    before.len() == now.len() && before.modified().ok() == now.modified().ok()
}

/// Gives a file new bytes, or makes it. `read` is what the new bytes were worked out from, and a
/// file that is no longer that is left alone. With `keep`, the old bytes are kept as a version, which
/// is the answer, and the file is marked as one the person didn't make.
pub(super) fn put(
    path: &Path,
    bytes: &[u8],
    read: Option<&Metadata>,
    keep: bool,
) -> Result<Option<i64>, String> {
    let name = display_name(path);
    if bytes.len() as u64 > READ_MOST {
        return Err(format!(
            "One write carries at most {} MB.",
            READ_MOST / (1024 * 1024)
        ));
    }
    let changed = || {
        format!("{name} was changed by someone else just now, so it was left as it is. Read it again first.")
    };
    if let Some(folder) = path.parent() {
        make_folders(folder)?;
    }
    let (folder, item) = parent(path, Access::Write)?;
    let error = |error: io::Error| failed(path, &error);
    let held = gated::held_name();
    let mark = || match keep {
        true => folder
            .open_write(&held)
            .and_then(|made| mark_from_agent(&made)),
        false => Ok(()),
    };
    let now = match folder.metadata(&item) {
        Ok(meta) if meta.is_file() => meta,
        Ok(_) => return Err(format!("{name} isn't a file, so it can't be written.")),
        Err(why) if why.kind() == io::ErrorKind::NotFound => {
            if read.is_some() {
                return Err(changed());
            }
            return Staged::new(&folder, &held, &mut &bytes[..], None)
                .and_then(|made| mark().and_then(|()| made.land_new(&item)))
                .map(|()| None)
                .map_err(|why| match why.kind() {
                    io::ErrorKind::AlreadyExists => changed(),
                    _ => error(why),
                });
        }
        Err(why) => return Err(error(why)),
    };
    if now.permissions().readonly() {
        return Err(format!("{name} is read-only, so it wasn't changed."));
    }
    let staged = Staged::over(&folder, &item, &held, &mut &bytes[..], &now).map_err(error)?;
    mark().map_err(error)?;
    let mut version = None;
    if keep {
        let old = folder.open_file(&item).map_err(error)?;
        let kept = versions::keep_open(path, "agent", old).ok_or_else(|| {
            format!("Misty couldn't keep the earlier version of {name}, so it wasn't changed.")
        })?;
        version = Some(kept);
    }
    let still = folder.metadata(&item).is_ok_and(|found| {
        unchanged(&now, &found) && read.is_none_or(|read| unchanged(read, &found))
    });
    if !still {
        return Err(changed());
    }
    staged.land_over(&item).map_err(error)?;
    Ok(version)
}

pub(super) fn write(path: &Path, input: &Value, keep: bool) -> Result<Value, String> {
    let content = input["content"]
        .as_str()
        .ok_or("Say content: the text to write.")?;
    let version = put(path, content.as_bytes(), None, keep)?;
    Ok(wrote(path, content, version))
}

fn wrote(path: &Path, content: &str, version: Option<i64>) -> Value {
    let mut done = json!({
        "path": shown(path),
        "bytes": content.len(),
        "sha256": hex::encode(Sha256::digest(content)),
    });
    if let Some(version) = version {
        // `files_restore` brings it back.
        done["earlierVersion"] = json!(version);
    }
    done
}

pub(super) fn edit(path: &Path, input: &Value, keep: bool) -> Result<Value, String> {
    let old = input["oldText"].as_str().unwrap_or("");
    let new = input["newText"].as_str().ok_or("Say newText.")?;
    let every = input["replaceAll"].as_bool().unwrap_or(false);
    if old.is_empty() {
        return Err("oldText must not be empty.".into());
    }
    let (bytes, read) = whole(path, READ_MOST)?;
    let existing = words(path, bytes)?;
    let found = existing.matches(old).count();
    if found == 0 {
        return Err(format!(
            "oldText was not found in '{}'. Re-read the file before editing.",
            path.display()
        ));
    }
    if found > 1 && !every {
        return Err(format!(
            "oldText matched {found} times in '{}'. Include more surrounding context or pass replaceAll: true.",
            path.display()
        ));
    }
    let updated = if every {
        existing.replace(old, new)
    } else {
        existing.replacen(old, new, 1)
    };
    let version = put(path, updated.as_bytes(), Some(&read), keep)?;
    let mut done = wrote(path, &updated, version);
    done["replacements"] = json!(if every { found } else { 1 });
    Ok(done)
}
