//! The files Antigravity keeps of its chats. Misty only ever reads them: a little at a time, without following a link,
//! and only the ones of the chat it runs and of the helpers that chat started.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "reads what Antigravity writes down about this very chat"
)]

use std::ffi::{OsStr, OsString};
use std::fs::{File, Metadata};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

const MOST_NAMES: usize = 8_192;
/// What a look reads of a log at most, and what is read of an old one to begin with.
const AT_ONCE: u64 = 2 * 1024 * 1024;
const LONGEST_LINE: usize = 4 * 1024 * 1024;

/// An ID that is safe as the name of a file.
pub fn plain_id(id: &str) -> bool {
    id.len() <= 128
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The folder Antigravity keeps its chats in.
#[derive(Clone, Debug)]
pub struct Home(PathBuf);

/// The value of a flag, written as `--name value` or `--name=value`.
fn flag<'a>(args: &'a [OsString], names: [&str; 4]) -> Option<&'a str> {
    let mut left = args.iter().map(|arg| arg.to_str().unwrap_or(""));
    let mut found = None;
    while let Some(arg) = left.next() {
        let (name, value) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (arg, None),
        };
        if names.contains(&name) {
            found = value
                .or_else(|| left.next())
                .filter(|value| !value.is_empty());
        }
    }
    found
}

impl Home {
    /// `env` and `args` are what the program was started with.
    pub fn of(env: &[(OsString, OsString)], args: &[OsString]) -> Option<Self> {
        let get = |key: &str| {
            env.iter()
                .find(|(name, _)| name == OsStr::new(key))
                .map(|(_, value)| PathBuf::from(value))
                .filter(|path| path.is_absolute())
        };
        let gemini = ["--gemini-dir", "--gemini_dir", "-gemini-dir", "-gemini_dir"];
        let app = [
            "--app-data-dir",
            "--app_data_dir",
            "-app-data-dir",
            "-app_data_dir",
        ];
        let mut home = match flag(args, gemini) {
            Some(dir) => PathBuf::from(dir),
            None => get("HOME").or_else(|| get("USERPROFILE"))?.join(".gemini"),
        };
        if !home.is_absolute() {
            return None;
        }
        // It puts this one below the other, also when it is written as a whole path.
        for part in Path::new(flag(args, app).unwrap_or("antigravity-cli")).components() {
            if matches!(part, Component::Normal(_) | Component::ParentDir) {
                home.push(part);
            }
        }
        Some(Self(home))
    }

    #[cfg(test)]
    pub fn at(folder: &Path) -> Self {
        Self(folder.to_owned())
    }

    /// The path of something in it, as long as none of the folders on the way is a link.
    fn path(&self, parts: &[&str]) -> Option<PathBuf> {
        let mut path = std::fs::canonicalize(&self.0).ok()?;
        let (last, folders) = parts.split_last()?;
        for folder in folders {
            path.push(folder);
            if !std::fs::symlink_metadata(&path).ok()?.is_dir() {
                return None;
            }
        }
        path.push(last);
        Some(path)
    }

    /// A file that is there and is no link, with what is known about it.
    pub fn file(&self, parts: &[&str]) -> Option<(PathBuf, Metadata)> {
        let path = self.path(parts)?;
        let about = std::fs::symlink_metadata(&path).ok()?;
        about.is_file().then_some((path, about))
    }

    fn open(&self, parts: &[&str]) -> Option<(File, Metadata)> {
        let (path, before) = self.file(parts)?;
        let file = File::open(path).ok()?;
        let about = file.metadata().ok()?;
        // Nobody may have put a link there in between.
        (same_file(&before) == same_file(&about)).then_some((file, about))
    }

    /// The names of the files in a folder that end with `ending`.
    pub fn names(&self, parts: &[&str], ending: &str) -> Vec<String> {
        let folder = self
            .path(parts)
            .filter(|path| std::fs::symlink_metadata(path).is_ok_and(|about| about.is_dir()));
        folder
            .and_then(|folder| std::fs::read_dir(folder).ok())
            .into_iter()
            .flatten()
            .flatten()
            .take(MOST_NAMES)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.ends_with(ending))
            .collect()
    }

    /// A small file, whole.
    pub fn json(&self, parts: &[&str], most: u64) -> Option<Value> {
        let (file, about) = self.open(parts)?;
        if about.len() > most {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(most).read_to_end(&mut bytes).ok()?;
        serde_json::from_slice(&bytes).ok()
    }
}

#[cfg(unix)]
pub fn same_file(about: &Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    (about.dev(), about.ino())
}

#[cfg(not(unix))]
pub fn same_file(_: &Metadata) -> (u64, u64) {
    (0, 0)
}

/// A log that is read along as it grows, line by line.
#[derive(Debug)]
pub struct Tail {
    session: String,
    /// How much of a log that is already there still counts. Without it, all of it does.
    from_end: Option<u64>,
    file: Option<(u64, u64)>,
    at: u64,
    left: Vec<u8>,
    /// The next line began before what was read.
    cut: bool,
}

impl Tail {
    /// The transcript of a chat.
    pub fn of(session: &str, from_end: Option<u64>) -> Self {
        Self {
            session: session.to_owned(),
            from_end,
            file: None,
            at: 0,
            left: Vec::new(),
            cut: false,
        }
    }

    /// The lines written since the last look.
    pub fn more(&mut self, home: &Home) -> Vec<Value> {
        self.read(home).unwrap_or_default()
    }

    fn read(&mut self, home: &Home) -> Option<Vec<Value>> {
        let parts = [
            "brain",
            self.session.as_str(),
            ".system_generated",
            "logs",
            "transcript.jsonl",
        ];
        let (mut file, about) = home.open(&parts)?;
        let (now, len) = (same_file(&about), about.len());
        if self.file != Some(now) || len < self.at {
            let first = self.file.replace(now).is_none();
            let skipped = self.from_end.filter(|_| first);
            self.at = skipped.map_or(0, |most| len.saturating_sub(most));
            self.cut = self.at > 0;
            self.left.clear();
        }
        file.seek(SeekFrom::Start(self.at)).ok()?;
        let mut bytes = Vec::new();
        let read = file.take(AT_ONCE).read_to_end(&mut bytes).ok()?;
        self.at += u64::try_from(read).ok()?;
        self.left.append(&mut bytes);
        let Some(end) = self.left.iter().rposition(|byte| *byte == b'\n') else {
            if self.left.len() > LONGEST_LINE {
                self.left.clear();
                self.cut = true;
            }
            return None;
        };
        let rest = self.left.split_off(end + 1);
        let whole = std::mem::replace(&mut self.left, rest);
        let skip = usize::from(std::mem::take(&mut self.cut));
        Some(
            whole
                .split(|byte| *byte == b'\n')
                .skip(skip)
                .filter_map(|line| serde_json::from_slice(line).ok())
                .collect(),
        )
    }
}
