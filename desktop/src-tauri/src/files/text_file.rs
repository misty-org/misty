//! Text files as Compare opens and saves them. A file is read whole, up to a size the page can
//! show, with a stamp of what it was; saving checks that stamp again, keeps the old bytes as a
//! version, and swaps the new ones in at once. The page works with plain line breaks. The file
//! saved to keeps its own: which kind each line ends with, whether the last line has one, and a
//! byte order mark.
use std::{
    ffi::OsStr,
    io::{self, Read},
    path::Path,
    time::UNIX_EPOCH,
};

use misty_core::files::{
    disk::{place, settle},
    staged::Staged,
    Access,
};
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::entry::{files_entry_for, FileEntry};
use super::listing::io_text;
use super::undo::{self, Change};
use super::unfinished::Unfinished;
use super::{failed, files_gate, versions};

const MOST_BYTES: u64 = 2 * 1024 * 1024;
const MOST_LINES: usize = 20_000;
const MARK: char = '\u{feff}';
/// How far a line is looked for in a file with several kinds of line break.
const LOOK_AHEAD: usize = 200;

const CHANGED: &str = "it changed since it was opened, so nothing was saved. Compare it again";
const TOO_BIG: &str = "it's over 2 MB, which is too big to compare line by line";
const TOO_LONG: &str = "it has over 20,000 lines, which is too many to compare line by line";
const NOT_TEXT: &str = "it isn't text, so it can't be compared line by line";
const NOT_UTF8: &str = "its text isn't in UTF-8, the only encoding Files can compare";

/// The stamp says what the file was when it was read, for saving over it later.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct TextFile {
    pub text: String,
    pub stamp: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Ending {
    Unix,
    Windows,
    OldMac,
}

impl Ending {
    fn text(self) -> &'static str {
        match self {
            Self::Unix => "\n",
            Self::Windows => "\r\n",
            Self::OldMac => "\r",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Line<'a> {
    text: &'a str,
    ending: Option<Ending>,
}

fn lines_of(text: &str) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['\n', '\r']) {
        let (line, after) = rest.split_at(at);
        let ending = if after.starts_with("\r\n") {
            Ending::Windows
        } else if after.starts_with('\r') {
            Ending::OldMac
        } else {
            Ending::Unix
        };
        lines.push(Line {
            text: line,
            ending: Some(ending),
        });
        rest = &after[ending.text().len()..];
    }
    if !rest.is_empty() {
        lines.push(Line {
            text: rest,
            ending: None,
        });
    }
    lines
}

fn without_mark(text: &str) -> &str {
    text.strip_prefix(MARK).unwrap_or(text)
}

/// The text with one kind of line break, as the page has it.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in lines_of(without_mark(text)) {
        out.push_str(line.text);
        if line.ending.is_some() {
            out.push('\n');
        }
    }
    out
}

fn usual(lines: &[Line<'_>]) -> Ending {
    let count = |kind| {
        lines
            .iter()
            .filter(|line| line.ending == Some(kind))
            .count()
    };
    let (unix, windows, old) = (
        count(Ending::Unix),
        count(Ending::Windows),
        count(Ending::OldMac),
    );
    if windows > unix && windows >= old {
        Ending::Windows
    } else if old > unix {
        Ending::OldMac
    } else {
        Ending::Unix
    }
}

/// How each line of `now` ends: as the same line did in `was`, or else as most lines there do.
fn endings(was: &[Line<'_>], now: &[Line<'_>]) -> Vec<Ending> {
    let most = usual(was);
    let mut ends = vec![most; now.len()];
    if was
        .iter()
        .all(|line| line.ending.is_none_or(|end| end == most))
    {
        return ends;
    }
    let same = |(a, b): &(&Line<'_>, &Line<'_>)| a.text == b.text;
    let first = was.iter().zip(now).take_while(same).count();
    let last = was[first..]
        .iter()
        .rev()
        .zip(now[first..].iter().rev())
        .take_while(same)
        .count();
    for at in 0..first {
        ends[at] = was[at].ending.unwrap_or(most);
    }
    for back in 1..=last {
        ends[now.len() - back] = was[was.len() - back].ending.unwrap_or(most);
    }
    let middle = &was[first..was.len() - last];
    let mut from = 0;
    for at in first..now.len() - last {
        let found = middle[from..]
            .iter()
            .take(LOOK_AHEAD)
            .position(|line| line.text == now[at].text);
        if let Some(found) = found {
            ends[at] = middle[from + found].ending.unwrap_or(most);
            from += found + 1;
        }
    }
    ends
}

/// The page's text with the line breaks, last line and mark of the file it is saved to.
fn shaped(text: &str, like: &str) -> String {
    let was = lines_of(without_mark(like));
    let now = lines_of(without_mark(text));
    let ends = endings(&was, &now);
    let closed = was
        .last()
        .or(now.last())
        .is_some_and(|line| line.ending.is_some());
    let mut out = String::with_capacity(text.len() + 3);
    if like.starts_with(MARK) {
        out.push(MARK);
    }
    for (at, line) in now.iter().enumerate() {
        out.push_str(line.text);
        if closed || at + 1 < now.len() {
            out.push_str(ends[at].text());
        }
    }
    out
}

fn stamp_of(meta: &std::fs::Metadata, bytes: &[u8]) -> String {
    let changed = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos());
    format!(
        "{}-{changed}-{}",
        meta.len(),
        hex::encode(Sha256::digest(bytes))
    )
}

fn decoded(bytes: Vec<u8>) -> Result<String, &'static str> {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return Err(NOT_UTF8);
    }
    if bytes.contains(&0) {
        return Err(NOT_TEXT);
    }
    let text = String::from_utf8(bytes).map_err(|_| NOT_UTF8)?;
    if lines_of(&text).len() > MOST_LINES {
        return Err(TOO_LONG);
    }
    Ok(text)
}

/// The file's own text and its stamp.
fn whole(path: &Path) -> Result<(String, String), String> {
    let told = |error: io::Error| failed(path, io_text(&error));
    let meta = files_gate::stat(path).map_err(told)?;
    if !meta.is_file() {
        return Err(failed(path, "only a file can be compared line by line"));
    }
    if files_gate::online_only(&meta) {
        return Err(failed(
            path,
            "it's only online. Open it first, which downloads it",
        ));
    }
    if meta.len() > MOST_BYTES {
        return Err(failed(path, TOO_BIG));
    }
    let mut file = files_gate::open_read(path).map_err(told)?;
    let meta = file.metadata().map_err(told)?;
    let mut bytes = Vec::new();
    (&mut file)
        .take(MOST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(told)?;
    if bytes.len() as u64 > MOST_BYTES {
        return Err(failed(path, TOO_BIG));
    }
    let stamp = stamp_of(&meta, &bytes);
    let text = decoded(bytes).map_err(|why| failed(path, why))?;
    Ok((text, stamp))
}

pub(crate) fn read(path: &Path) -> Result<TextFile, String> {
    let (text, stamp) = whole(path)?;
    Ok(TextFile {
        text: plain(&text),
        stamp,
    })
}

fn fits(path: &Path, text: &str) -> Result<(), String> {
    if text.len() as u64 > MOST_BYTES {
        return Err(failed(path, "the text is over 2 MB, too much to save here"));
    }
    Ok(())
}

/// Saves over a file that is still as it was opened, and keeps what it held as a version.
pub(crate) fn save(path: &Path, text: &str, stamp: &str) -> Result<TextFile, String> {
    let told = |error: io::Error| failed(path, io_text(&error));
    fits(path, text)?;
    let unchanged = || match whole(path) {
        Ok((was, now)) if now == stamp => Ok(was),
        Ok(_) => Err(failed(path, CHANGED)),
        Err(error) => Err(error),
    };
    let was = unchanged()?;
    let (dir, name) = files_gate::parent(path, Access::Write).map_err(told)?;
    let meta = dir.metadata(&name).map_err(told)?;
    if meta.permissions().readonly() {
        return Err(failed(path, "it's read-only, so it wasn't changed"));
    }
    let made = Unfinished::new(dir.path());
    let bytes = shaped(text, &was).into_bytes();
    let staged =
        Staged::over(&dir, &name, made.name(), &mut bytes.as_slice(), &meta).map_err(told)?;
    versions::keep_for_files(path, "person").ok_or_else(|| {
        failed(
            path,
            "Misty couldn't keep the version it holds now, so nothing was saved",
        )
    })?;
    unchanged()?;
    staged.land_over(&name).map_err(told)?;
    settle::flush_folder(&dir).map_err(told)?;
    read(path)
}

/// Saves as a new file beside others, never in place of one. Its lines end as they do in `like`.
pub(crate) fn save_new(
    window: &str,
    folder: &Path,
    name: &str,
    text: &str,
    like: &Path,
) -> Result<FileEntry, String> {
    let name = super::ops::valid_name(name)?;
    let target = folder.join(name);
    fits(&target, text)?;
    let told = |error: io::Error| match error.kind() {
        io::ErrorKind::AlreadyExists => format!("The name {name} is already taken."),
        _ => failed(&target, io_text(&error)),
    };
    let (like, _) = whole(like)?;
    let dir = files_gate::dir(folder, Access::Write).map_err(told)?;
    if files_gate::holds(&dir, OsStr::new(name)).map_err(told)? {
        return Err(format!("The name {name} is already taken."));
    }
    let made = Unfinished::new(dir.path());
    let mut file = dir.create_file(made.name()).map_err(told)?;
    io::copy(&mut shaped(text, &like).as_bytes(), &mut file)
        .and_then(|_| file.sync_all())
        .map_err(told)?;
    drop(file);
    place::rename_new(&dir, made.name(), &dir, OsStr::new(name)).map_err(told)?;
    settle::flush_folder(&dir).map_err(told)?;
    undo::record(window, "New File", Change::Created(target.clone()));
    super::search::note_added(&target);
    files_entry_for(&target).map_err(told)
}

#[cfg(test)]
#[path = "text_file_tests.rs"]
mod text_file_tests;
