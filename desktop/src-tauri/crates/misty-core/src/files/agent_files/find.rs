//! Finding files by their names and by what they say. A folder an agent may not open is passed by,
//! and so is what is in it. A search stops at a limit and says so.
use std::{
    fs::File,
    io::{BufRead, BufReader},
    path::Path,
    time::{Duration, Instant},
};

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde_json::{json, Value};

use super::{failed, open, optional, shown, text};
use crate::files::{
    disk::{walk, ItemKind, WalkFlow, WalkFor, WalkStep},
    Access,
};

const VISIT_MOST: usize = 100_000;
const FOUND_MOST: u64 = 1_000;
const HITS_MOST: u64 = 500;
const FILE_MOST: u64 = 10 * 1024 * 1024;
const TIME_MOST: Duration = Duration::from_secs(20);
const LINE_SHOWN: usize = 500;
const RULES_MOST: u64 = 1024 * 1024;

fn limit(input: &Value, usual: u64, most: u64) -> usize {
    input["limit"].as_u64().unwrap_or(usual).clamp(1, most) as usize
}

/// Folders of things no one wrote here.
fn heavy(name: &str) -> bool {
    matches!(
        name,
        "node_modules" | ".git" | "target" | ".venv" | "__pycache__"
    )
}

fn matcher(root: &Path, patterns: &[&str]) -> Result<Gitignore, String> {
    let unread = |error: ignore::Error| format!("That pattern doesn't read: {error}");
    let mut builder = GitignoreBuilder::new(root);
    for pattern in patterns {
        builder.add_line(None, pattern).map_err(unread)?;
    }
    builder.build().map_err(unread)
}

/// What the folder's own `.gitignore` leaves out. A line that doesn't read is passed by.
fn gitignored(root: &Path) -> Option<Gitignore> {
    let rules = open::read_text(&root.join(".gitignore"), RULES_MOST).ok()?;
    let mut builder = GitignoreBuilder::new(root);
    for rule in rules.lines() {
        let _ = builder.add_line(None, rule);
    }
    builder.build().ok().filter(|rules| !rules.is_empty())
}

/// Which items of a folder a search looks at, and for how long.
struct Look {
    hidden: bool,
    rules: Option<Gitignore>,
    seen: usize,
    started: Instant,
    /// Whether nothing was left unseen for want of time or room.
    complete: bool,
}

impl Look {
    fn new(hidden: bool, rules: Option<Gitignore>) -> Self {
        Self {
            hidden,
            rules,
            seen: 0,
            started: Instant::now(),
            complete: true,
        }
    }

    /// Goes through a folder. `visit` says whether to go on.
    fn over(
        &mut self,
        root: &Path,
        visit: &mut dyn FnMut(&WalkStep<'_>, bool) -> bool,
    ) -> Result<(), String> {
        walk::walk(root, Access::Read, WalkFor::Agent, &mut |step| {
            self.seen += 1;
            if self.seen > VISIT_MOST || self.started.elapsed() > TIME_MOST {
                self.complete = false;
                return Ok(WalkFlow::Stop);
            }
            let name = step.item.name.to_string_lossy();
            let folder = step.item.kind == ItemKind::Dir;
            let passed = (!self.hidden && name.starts_with('.'))
                || (folder && heavy(&name))
                || self
                    .rules
                    .as_ref()
                    .is_some_and(|rules| rules.matched(step.relative, folder).is_ignore());
            if passed {
                return Ok(WalkFlow::SkipDir);
            }
            if visit(&step, folder) {
                return Ok(WalkFlow::Continue);
            }
            self.complete = false;
            Ok(WalkFlow::Stop)
        })
        .map_err(|error| failed(root, &error))
    }
}

fn words(input: &Value) -> Result<Vec<String>, String> {
    Ok(text(input, "query")?
        .split_whitespace()
        .map(str::to_lowercase)
        .collect())
}

fn found(matches: Vec<String>, complete: bool) -> Value {
    json!({ "matches": matches, "count": matches.len(), "truncated": !complete })
}

/// Files and folders whose names hold every word.
pub(super) fn search(root: &Path, input: &Value) -> Result<Value, String> {
    let words = words(input)?;
    let limit = limit(input, 50, 200);
    let mut look = Look::new(words.iter().any(|word| word.starts_with('.')), None);
    let mut matches = Vec::new();
    look.over(root, &mut |step, _| {
        let name = step.item.name.to_string_lossy().to_lowercase();
        if words.iter().all(|word| name.contains(word.as_str())) {
            matches.push(shown(&step.dir.path().join(&step.item.name)));
        }
        matches.len() < limit
    })?;
    Ok(found(matches, look.complete))
}

/// Files whose path in the folder fits a pattern, and folders when the pattern ends in a slash.
pub(super) fn glob(root: &Path, input: &Value) -> Result<Value, String> {
    let pattern = text(input, "pattern")?;
    let folders = pattern.ends_with('/');
    let wanted = matcher(root, &[pattern])?;
    let limit = limit(input, 500, FOUND_MOST);
    let rules = (input["gitignore"].as_bool() != Some(false))
        .then(|| gitignored(root))
        .flatten();
    let mut look = Look::new(input["hidden"].as_bool().unwrap_or(true), rules);
    let mut matches = Vec::new();
    look.over(root, &mut |step, folder| {
        if folder == folders && wanted.matched(step.relative, folder).is_ignore() {
            matches.push(shown(&step.dir.path().join(&step.item.name)));
        }
        matches.len() < limit
    })?;
    Ok(found(matches, look.complete))
}

fn hits(hits: Vec<Value>, complete: bool) -> Value {
    json!({ "hits": hits, "truncated": !complete })
}

/// The lines of a file that `wanted` takes. Says whether there is room for more.
fn lines_of(
    file: File,
    path: &Path,
    limit: usize,
    wanted: &dyn Fn(&str) -> bool,
    hits: &mut Vec<Value>,
) -> bool {
    let mut reader = BufReader::new(file);
    match reader.fill_buf() {
        Ok(head) if !head.contains(&0) => {}
        _ => return true,
    }
    let mut line = Vec::new();
    for number in 1u64.. {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_end_matches(['\r', '\n']);
        if !wanted(text) {
            continue;
        }
        let mut said: String = text.chars().take(LINE_SHOWN).collect();
        if said.len() < text.len() {
            said.push('…');
        }
        hits.push(json!({ "path": shown(path), "line": number, "text": said }));
        if hits.len() >= limit {
            return false;
        }
    }
    true
}

/// Reads through the files `only` takes, or the one file `root` is.
fn lines_in(
    root: &Path,
    mut look: Look,
    limit: usize,
    only: Option<&Gitignore>,
    wanted: &dyn Fn(&str) -> bool,
) -> Result<Value, String> {
    let mut lines = Vec::new();
    let (parent, name) = open::parent(root, Access::Read)?;
    let meta = parent
        .metadata(&name)
        .map_err(|error| failed(root, &error))?;
    if meta.is_file() {
        let file = parent
            .open_file(&name)
            .map_err(|error| failed(root, &error))?;
        let complete = lines_of(file, root, limit, wanted, &mut lines);
        return Ok(hits(lines, complete));
    }
    look.over(root, &mut |step, _| {
        let fits = step.item.kind == ItemKind::File
            && step.item.len <= FILE_MOST
            && only.is_none_or(|only| only.matched(step.relative, false).is_ignore());
        if !fits {
            return true;
        }
        match step.dir.open_file(&step.item.name) {
            Ok(file) => {
                let path = step.dir.path().join(&step.item.name);
                lines_of(file, &path, limit, wanted, &mut lines)
            }
            Err(_) => true,
        }
    })?;
    Ok(hits(lines, look.complete))
}

pub(super) fn grep(root: &Path, input: &Value) -> Result<Value, String> {
    let pattern = input["pattern"]
        .as_str()
        .filter(|pattern| !pattern.is_empty())
        .ok_or("Say pattern.")?;
    let source = if input["literal"].as_bool() == Some(true) {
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
        .map(|glob| matcher(root, &[glob]))
        .transpose()?;
    let look = Look::new(input["hidden"].as_bool().unwrap_or(false), gitignored(root));
    let limit = limit(input, 100, HITS_MOST);
    lines_in(root, look, limit, only.as_ref(), &|line| {
        wanted.is_match(line)
    })
}

/// Lines that hold every word.
pub(super) fn search_content(root: &Path, input: &Value) -> Result<Value, String> {
    let words = words(input)?;
    let look = Look::new(false, gitignored(root));
    let limit = limit(input, 50, 200);
    lines_in(root, look, limit, None, &|line| {
        let line = line.to_lowercase();
        words.iter().all(|word| line.contains(word.as_str()))
    })
}
