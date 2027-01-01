//! Follows a command step by step and finds what it would lose.
#![allow(
    clippy::disallowed_methods,
    reason = "looks at whether a path exists and reads a script an agent is about to run; nothing is changed"
)]

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use super::git::{own_alias, Repo, Unsaved};
use super::shell::{self, braces, shown, Command, Join, Part, Step, Word, ANY, STAR, UNKNOWN};
use super::{home_of, Hold, Place, Wall};
use crate::engine::providers::acp::client_policy::{inside, real_path};

const MAX_DEPTH: usize = 8;
const MAX_SCRIPT: u64 = 256 * 1024;
const MAX_STEPS: usize = 4_000;
/// Different words one variable or pattern may stand for.
const MAX_WORDS: usize = 200;

const SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh", "fish", "ash"];
const INTERPRETERS: &[&str] = &[
    "python", "python3", "node", "ruby", "irb", "perl", "php", "psql", "mysql", "mariadb",
];
/// Programs whose output names files under what they were given, or passes on what they read.
const LISTS_FILES: &[&str] = &["find", "fd", "ls", "grep", "rg", "git", "echo", "printf"];
const PASSES_ON: &[&str] = &[
    "sort", "uniq", "head", "tail", "sed", "awk", "tr", "cut", "grep", "rg", "xargs", "tee",
];
/// Folders that tools make again by themselves.
const MADE_AGAIN: &[&str] = &[
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    ".next",
    ".nuxt",
    ".turbo",
    ".cache",
    ".parcel-cache",
    ".svelte-kit",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".venv",
    "venv",
    ".gradle",
    "DerivedData",
    "Pods",
    "coverage",
    ".DS_Store",
    "tmp",
    "logs",
];
const MADE_AGAIN_ENDINGS: &[&str] = &["pyc", "o", "class", "log", "tsbuildinfo"];
const SHARED_BRANCHES: &[&str] = &[
    "main",
    "master",
    "trunk",
    "develop",
    "production",
    "release",
];

type Held = Result<(), Hold>;

fn hold(wall: Wall, why: impl Into<String>) -> Held {
    Err(Hold {
        wall,
        why: why.into(),
    })
}

pub fn command(text: &str, cwd: Option<&Path>, place: &Place) -> Option<Hold> {
    let cwd = cwd
        .map(Path::to_path_buf)
        .or_else(|| place.folders.first().cloned());
    Run::new(place, cwd).read(text).err()
}

pub fn deletes(paths: &[String], place: &Place) -> Option<Hold> {
    let run = Run::new(place, place.folders.first().cloned());
    paths.iter().find_map(|path| run.delete(path, true).err())
}

/// What the command before a pipe hands to the next one.
#[derive(Clone)]
enum Feed {
    Nothing,
    /// Exactly this text.
    Text(String),
    /// Names of files under these paths.
    Files(Vec<String>),
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kept {
    No,
    Added,
    /// They are in a commit or the stash.
    Saved,
}

#[derive(Clone)]
struct Run<'a> {
    place: &'a Place,
    home: Option<PathBuf>,
    cwd: Option<PathBuf>,
    /// The folders a `(` will come back to.
    back: Vec<Option<PathBuf>>,
    vars: HashMap<String, Vec<String>>,
    /// Files this same command wrote, with what is in them.
    written: HashMap<PathBuf, String>,
    feed: Feed,
    /// What the commands before this one did with the changes that were there.
    kept: Kept,
    /// It runs a file, where a path that can't be filled in goes on.
    script: Option<PathBuf>,
    /// It runs on another computer or in a container, where nothing can be looked up.
    away: bool,
    depth: usize,
    steps: usize,
}

fn known(text: &str) -> bool {
    !text.contains(UNKNOWN)
}

fn name_of(word: &str) -> String {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    name.strip_suffix(".exe").unwrap_or(name).to_owned()
}

fn list(names: &[String]) -> String {
    let mut text = names
        .iter()
        .take(3)
        .map(|name| name.trim_end_matches('/').to_owned())
        .collect::<Vec<_>>()
        .join(", ");
    if names.len() > 3 {
        text.push_str(&format!(" and {} more", names.len() - 3));
    }
    text
}

fn count(number: usize, one: &str, many: &str) -> String {
    match number {
        1 => format!("1 {one}"),
        number => format!("{number} {many}"),
    }
}

/// Whether short options such as `-rf` hold this letter, or the long name is there.
fn has(args: &[String], letter: char, long: &str) -> bool {
    args.iter().take_while(|arg| *arg != "--").any(|arg| {
        if let Some(name) = arg.strip_prefix("--") {
            !long.is_empty() && name.split('=').next() == Some(long)
        } else {
            arg.len() > 1 && arg.starts_with('-') && arg[1..].contains(letter)
        }
    })
}

fn named(args: &[String], long: &str) -> bool {
    has(args, '\0', long)
}

/// Everything that isn't an option.
fn plain_words(args: &[String]) -> Vec<String> {
    let mut ended = false;
    args.iter()
        .filter(|arg| {
            if !ended && *arg == "--" {
                ended = true;
                return false;
            }
            ended || !arg.starts_with('-') || arg.len() == 1
        })
        .cloned()
        .collect()
}

/// Leaves out options, and the word after each of `valued`. What is left starts with the first other word.
fn after_options<'w>(args: &'w [String], valued: &[&str]) -> &'w [String] {
    let mut at = 0;
    while let Some(arg) = args.get(at) {
        if arg == "--" {
            return &args[at + 1..];
        }
        if !arg.starts_with('-') || arg.len() == 1 {
            break;
        }
        at += if valued.contains(&arg.as_str()) { 2 } else { 1 };
    }
    args.get(at..).unwrap_or_default()
}

/// The words as a shell would have to be given them again. Marks for what isn't known stay marks.
fn joined(words: &[String]) -> String {
    let words: Vec<String> = words.iter().map(|word| quote(word)).collect();
    words.join(" ")
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn made_again(path: &str) -> bool {
    let path = Path::new(path.trim_end_matches('/'));
    path.components().any(|part| {
        matches!(part, Component::Normal(name) if MADE_AGAIN.contains(&name.to_string_lossy().as_ref()))
    }) || path
        .extension()
        .is_some_and(|ending| MADE_AGAIN_ENDINGS.contains(&ending.to_string_lossy().as_ref()))
}

/// Takes `.` and `..` out of a path without following links.
fn tidy(path: &Path) -> PathBuf {
    let mut tidy = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                tidy.pop();
            }
            Component::CurDir => {}
            other => tidy.push(other),
        }
    }
    tidy
}

/// Where a path really is. The last part isn't followed: deleting a link leaves what it points to alone.
fn real(path: &Path) -> PathBuf {
    let path = tidy(path);
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => {
            real_path(parent).map_or(path.clone(), |real| real.join(name))
        }
        _ => path,
    }
}

impl<'a> Run<'a> {
    fn new(place: &'a Place, cwd: Option<PathBuf>) -> Self {
        Self {
            place,
            home: home_of(place),
            cwd,
            back: Vec::new(),
            vars: HashMap::new(),
            written: HashMap::new(),
            feed: Feed::Nothing,
            kept: Kept::No,
            script: None,
            away: false,
            depth: 0,
            steps: 0,
        }
    }

    fn strict(&self) -> bool {
        self.place.strict
    }

    /// Reads text that runs inside this command, such as the one in `sh -c`.
    fn read_inside(&self, text: &str) -> Held {
        self.read_as(text, |_| {})
    }

    fn read_as(&self, text: &str, change: impl FnOnce(&mut Self)) -> Held {
        if self.depth >= MAX_DEPTH {
            return Ok(());
        }
        let mut inner = self.clone();
        inner.depth += 1;
        inner.feed = Feed::Nothing;
        inner.back.clear();
        change(&mut inner);
        inner.read(text)
    }

    fn read(&mut self, text: &str) -> Held {
        for step in shell::read(text) {
            self.steps += 1;
            if self.steps > MAX_STEPS {
                return Ok(());
            }
            match step {
                Step::Enter => self.back.push(self.cwd.clone()),
                Step::Leave => {
                    if let Some(cwd) = self.back.pop() {
                        self.cwd = cwd;
                    }
                }
                Step::Run(command) => self.step(&command)?,
            }
        }
        Ok(())
    }

    // Filling words in.

    fn variable(&self, name: &str) -> Option<Vec<String>> {
        if let Some(values) = self.vars.get(name) {
            return Some(values.clone());
        }
        match name {
            "PWD" => return Some(vec![self.cwd.as_ref()?.display().to_string()]),
            "HOME" => return Some(vec![self.home.as_ref()?.display().to_string()]),
            "?" | "#" | "$" | "!" | "-" | "RANDOM" | "SECONDS" => return Some(vec!["0".into()]),
            "0" | "BASH_SOURCE" | "BASH_SOURCE[0]" => {
                return Some(vec![self.script.as_ref()?.display().to_string()])
            }
            _ => {}
        }
        if self.away || name.chars().all(|one| one.is_ascii_digit()) {
            return None;
        }
        let given = self.place.env.iter().find(|(key, _)| key == name);
        given
            .map(|(_, value)| value.clone())
            .or_else(|| std::env::var(name).ok())
            .map(|value| vec![value])
    }

    /// What `${...}` stands for.
    fn braced(&self, inside: &str) -> Vec<String> {
        let unknown = || vec![UNKNOWN.to_string()];
        if let Some(values) = self.variable(inside) {
            return values;
        }
        let end = inside
            .find(|one: char| !one.is_ascii_alphanumeric() && one != '_')
            .unwrap_or(inside.len());
        let (name, rest) = inside.split_at(end);
        if name.is_empty() {
            return unknown();
        }
        let value = self
            .variable(name)
            .filter(|values| values.iter().any(|value| !value.is_empty()));
        let fallback = rest.trim_start_matches(':');
        match (value, fallback.chars().next()) {
            (Some(values), Some('-' | '=' | '?')) => values,
            (None, Some('-' | '=')) => {
                let words = shell::read(&fallback[1..]);
                match words.as_slice() {
                    [] => vec![String::new()],
                    [Step::Run(command)] if command.words.len() == 1 => {
                        self.word(&command.words[0])
                    }
                    _ => unknown(),
                }
            }
            _ => unknown(),
        }
    }

    /// What `$(...)` prints, for the few commands that only name a place.
    fn printed(&self, text: &str) -> String {
        let unknown = UNKNOWN.to_string();
        let mut run = self.clone();
        let mut printed = None;
        for step in shell::read(text) {
            let Step::Run(command) = step else {
                return unknown;
            };
            let words = run.words(&command.words);
            let Some(name) = words.first().map(|word| name_of(word)) else {
                return unknown;
            };
            let args = &words[1..];
            let last = plain_words(args).last().cloned();
            printed = match name.as_str() {
                "cd" => {
                    run.cwd = run.resolve(last.as_deref().unwrap_or("~"));
                    None
                }
                "pwd" => run.cwd.as_ref().map(|cwd| cwd.display().to_string()),
                "mktemp" => Some(format!("{}/mktemp", std::env::temp_dir().display())),
                "git" if words.iter().any(|word| word == "--show-toplevel") => run
                    .cwd
                    .as_deref()
                    .and_then(Repo::at)
                    .and_then(|repo| Some(repo.root()?.display().to_string())),
                "dirname" => last.map(|path| {
                    let parent = Path::new(&path).parent().map(Path::to_path_buf);
                    let parent = parent.filter(|parent| !parent.as_os_str().is_empty());
                    parent.unwrap_or_else(|| ".".into()).display().to_string()
                }),
                "realpath" | "readlink" | "echo" => last,
                "basename" => last.map(|path| name_of(&path)),
                "which" | "command" | "type" => last,
                "date" | "uname" | "whoami" | "hostname" | "nproc" | "id" => Some("x".into()),
                _ => return unknown,
            };
        }
        printed.unwrap_or(unknown)
    }

    /// Everything one word may stand for.
    fn word(&self, word: &[Part]) -> Vec<String> {
        let mut found = vec![String::new()];
        for (at, part) in word.iter().enumerate() {
            let values = match part {
                Part::Text(text) => {
                    let mut text = text.clone();
                    if at == 0 && (text == "~" || text.starts_with("~/")) {
                        if let Some(home) = self.home.as_ref().filter(|_| !self.away) {
                            text.replace_range(..1, &home.display().to_string());
                        }
                    }
                    vec![text]
                }
                Part::Quoted(text) => vec![text.clone()],
                Part::Var(name, _) => self.braced(name),
                Part::Run(text, _) => vec![self.printed(text)],
            };
            found = found
                .iter()
                .flat_map(|start| values.iter().map(move |value| format!("{start}{value}")))
                .take(MAX_WORDS)
                .collect();
        }
        found.iter().flat_map(|text| braces(text)).collect()
    }

    fn words(&self, words: &[Word]) -> Vec<String> {
        words
            .iter()
            .flat_map(|word| {
                let bare = word
                    .iter()
                    .any(|part| matches!(part, Part::Var(_, false) | Part::Run(_, false)));
                let found = self.word(word);
                if !bare {
                    return found;
                }
                // An unquoted variable falls apart at its blanks, and is no word at all when it is empty.
                found
                    .iter()
                    .flat_map(|text| text.split_whitespace().map(str::to_owned))
                    .collect()
            })
            .take(MAX_WORDS * 10)
            .collect()
    }

    fn resolve(&self, path: &str) -> Option<PathBuf> {
        let path = if path == "~" || path.starts_with("~/") {
            let rest = path[1..].trim_start_matches('/');
            self.home.as_ref()?.join(rest)
        } else {
            PathBuf::from(path)
        };
        if !known(&path.to_string_lossy()) {
            return None;
        }
        let whole = if path.is_absolute() {
            path
        } else {
            self.cwd.as_ref()?.join(path)
        };
        Some(tidy(&whole))
    }

    // One step.

    fn step(&mut self, command: &Command) -> Held {
        if command.join != Join::Pipe {
            self.feed = Feed::Nothing;
        }
        if command.join != Join::And {
            self.kept = Kept::No;
        }
        for part in command.words.iter().flatten().chain(
            command
                .redirects
                .iter()
                .flat_map(|redirect| redirect.to.iter()),
        ) {
            if let Part::Run(text, _) = part {
                self.read_inside(text)?;
            }
        }
        let mut words = command.words.as_slice();
        let mut set = Vec::new();
        while let Some((name, value)) = words.first().and_then(assignment) {
            set.push((name, self.word(&value)));
            words = &words[1..];
        }
        let only_sets = words.is_empty();
        let sets_first = !set.is_empty();
        let kept = self.vars.clone();
        self.vars.extend(set);
        let typed = command
            .typed
            .as_ref()
            .map(|text| self.word(text).concat())
            .filter(|_| !command.typed.as_ref().is_some_and(Vec::is_empty));
        if let Some(text) = typed {
            self.feed = Feed::Text(text);
        }
        let words = self.words(words);
        self.redirects(command, &words)?;
        let held = self.run(&words);
        self.feed = self.hands_on(&words);
        if !only_sets && sets_first {
            // `NAME=value command` counts for that command alone, unless the command sets variables itself.
            let sets = [
                "export", "local", "declare", "typeset", "readonly", "for", "read",
            ];
            let lasting = words
                .first()
                .is_some_and(|name| sets.contains(&name.as_str()));
            if !lasting {
                self.vars = kept;
            }
        }
        held
    }

    fn redirects(&mut self, command: &Command, words: &[String]) -> Held {
        for redirect in &command.redirects {
            let target = self.word(&redirect.to).concat();
            match redirect.op {
                ">" => {
                    if [
                        "/dev/disk",
                        "/dev/rdisk",
                        "/dev/sd",
                        "/dev/nvme",
                        "/dev/vd",
                        "/dev/hd",
                    ]
                    .iter()
                    .any(|disk| target.starts_with(disk))
                    {
                        return hold(
                            Wall::WipesDisk,
                            format!("This writes over the disk {target}."),
                        );
                    }
                    let empties = words.is_empty()
                        || matches!(words.first().map(String::as_str), Some(":" | "true"));
                    if empties && !target.is_empty() {
                        self.delete(&target, false)?;
                    }
                }
                "<" if matches!(self.feed, Feed::Nothing) => self.feed = Feed::Unknown,
                _ => {}
            }
            if matches!(redirect.op, ">" | ">>") {
                let text = match (words.first().map(String::as_str), &self.feed) {
                    (Some("cat" | "tee"), Feed::Text(text)) => Some(text.clone()),
                    (Some("echo" | "printf"), _) => self.said(words),
                    _ => None,
                };
                if let (Some(path), Some(text)) = (self.resolve(&target), text) {
                    let whole = self.written.entry(path).or_default();
                    if redirect.op == ">" {
                        whole.clear();
                    }
                    whole.push_str(&text);
                    whole.push('\n');
                }
            }
        }
        Ok(())
    }

    /// What `echo` or `printf` prints.
    fn said(&self, words: &[String]) -> Option<String> {
        let name = words.first()?;
        if name != "echo" && name != "printf" {
            return None;
        }
        let args = after_options(&words[1..], &[]);
        Some(args.join(" ").replace("\\n", "\n"))
    }

    fn hands_on(&self, words: &[String]) -> Feed {
        let Some(name) = words.first().map(|word| name_of(word)) else {
            return Feed::Nothing;
        };
        if let Some(text) = self.said(words) {
            return Feed::Text(text);
        }
        if name == "cat" && words.len() == 1 {
            return self.feed.clone();
        }
        if !matches!(self.feed, Feed::Nothing) && PASSES_ON.contains(&name.as_str()) {
            return self.feed.clone();
        }
        if !LISTS_FILES.contains(&name.as_str()) {
            return Feed::Unknown;
        }
        let args = &words[1..];
        let mut roots: Vec<String> = if name == "find" {
            find_roots(args).to_vec()
        } else {
            plain_words(args)
                .into_iter()
                .filter(|word| {
                    !known(word)
                        || ["/", "~", "../"]
                            .iter()
                            .any(|start| word.starts_with(start))
                        || word == ".."
                })
                .collect()
        };
        if roots.is_empty() {
            roots.push(".".into());
        }
        Feed::Files(roots.iter().map(|root| format!("{root}/{STAR}x")).collect())
    }

    fn run(&mut self, words: &[String]) -> Held {
        let Some(first) = words.first() else {
            return Ok(());
        };
        let args = &words[1..];
        if !known(first) {
            return self.unnamed(args);
        }
        let name = name_of(first);
        match name.as_str() {
            "cd" | "pushd" => {
                let to = plain_words(args).first().cloned();
                self.cwd = match to.as_deref() {
                    Some("-") => None,
                    Some(to) => self.resolve(to),
                    None => self.home.clone(),
                };
                Ok(())
            }
            "popd" => {
                self.cwd = None;
                Ok(())
            }
            "export" | "local" | "declare" | "typeset" | "readonly" => {
                for word in args {
                    if let Some((name, value)) = word.split_once('=') {
                        self.vars.insert(name.to_owned(), vec![value.to_owned()]);
                    }
                }
                Ok(())
            }
            "for" | "select" => {
                if let (Some(name), Some("in")) = (args.first(), args.get(1).map(String::as_str)) {
                    self.vars.insert(name.clone(), args[2..].to_vec());
                }
                Ok(())
            }
            "read" => {
                let value = match &self.feed {
                    Feed::Files(files) => files.clone(),
                    Feed::Text(text) => text.split_whitespace().map(str::to_owned).collect(),
                    _ => vec![UNKNOWN.to_string()],
                };
                for name in plain_words(args) {
                    self.vars.insert(name, value.clone());
                }
                Ok(())
            }
            "echo" | "printf" | "test" | "[" | "[[" | ":" | "true" | "false" => Ok(()),
            "eval" => self.read_same(&args.join(" ")),
            "source" | "." => match args.first() {
                Some(file) => self.file(file, &args[1..]),
                None => Ok(()),
            },
            _ => self
                .wrapped(&name, args)
                .unwrap_or_else(|| self.program(first, &name, args)),
        }
    }

    /// `eval` runs in this same shell, so what it sets stays.
    fn read_same(&mut self, text: &str) -> Held {
        if self.depth >= MAX_DEPTH {
            return Ok(());
        }
        self.depth += 1;
        let held = self.read(text);
        self.depth -= 1;
        held
    }

    /// Nobody can tell which program this is, so its words have to say it.
    fn unnamed(&mut self, args: &[String]) -> Held {
        if self.script.is_some() {
            return Ok(());
        }
        let deletes = has(args, 'r', "recursive") && has(args, 'f', "force");
        let is_git = args.iter().any(|arg| GIT_KNOWS.contains(&arg.as_str()));
        let held = if deletes || !is_git {
            Ok(())
        } else {
            self.git(args)
        };
        if deletes || held.is_err() {
            return hold(
                Wall::DeletesOutside,
                "Misty can't tell which program this runs, and it looks like one that deletes work.",
            );
        }
        Ok(())
    }

    /// Programs that only start another one.
    fn wrapped(&mut self, name: &str, args: &[String]) -> Option<Held> {
        let rest = match name {
            "sudo" => after_options(args, &["-u", "-g", "-h", "-p", "-C", "-r", "-t", "-U"]),
            "doas" => after_options(args, &["-u", "-C"]),
            "nohup" | "setsid" | "builtin" | "busybox" | "time" | "unbuffer" | "rtk" => {
                after_options(args, &[])
            }
            "nice" => after_options(args, &["-n"]),
            "ionice" => after_options(args, &["-c", "-n", "-p"]),
            "stdbuf" => after_options(args, &["-i", "-o", "-e"]),
            "caffeinate" => after_options(args, &["-t", "-w"]),
            "arch" => after_options(args, &["-arch"]),
            "exec" => after_options(args, &["-a"]),
            "command" if args.first().is_some_and(|arg| arg == "-v" || arg == "-V") => {
                return Some(Ok(()))
            }
            "command" => after_options(args, &[]),
            "timeout" | "gtimeout" => {
                let rest = after_options(args, &["-k", "-s"]);
                rest.get(1..).unwrap_or_default()
            }
            "env" => return Some(self.env(args)),
            "npx" | "bunx" | "pnpx" | "uvx" => after_options(args, &["-p", "--package"]),
            "npm" | "pnpm" | "yarn" | "bun" | "uv" | "poetry" | "bundle" | "mise" | "direnv" => {
                match args.first().map(String::as_str) {
                    Some("exec" | "dlx" | "x") => after_options(&args[1..], &["-w", "-F"]),
                    Some("run") if matches!(name, "uv" | "poetry") => {
                        after_options(&args[1..], &[])
                    }
                    _ => return None,
                }
            }
            "xargs" | "parallel" => return Some(self.xargs(args)),
            "su" => {
                let at = args
                    .iter()
                    .position(|arg| arg == "-c" || arg == "--command")?;
                return Some(self.read_inside(args.get(at + 1)?));
            }
            "ssh" => {
                let valued = [
                    "-p", "-i", "-l", "-o", "-F", "-L", "-R", "-D", "-J", "-b", "-c", "-E", "-m",
                    "-S", "-W", "-w", "-O", "-Q", "-I", "-e", "-B",
                ];
                let rest = after_options(args, &valued);
                let text = rest.get(1..).unwrap_or_default().join(" ");
                return Some(self.read_as(&text, |run| {
                    run.away = true;
                    run.cwd = None;
                }));
            }
            "docker" | "podman" | "kubectl" => {
                let at = args.iter().position(|arg| arg == "exec")?;
                let valued = [
                    "-u",
                    "--user",
                    "-w",
                    "--workdir",
                    "-e",
                    "--env",
                    "-n",
                    "--namespace",
                    "-c",
                    "--container",
                    "--index",
                    "-f",
                ];
                let rest = after_options(&args[at + 1..], &valued);
                let rest = rest.get(1..).unwrap_or_default();
                let rest = after_options(rest, &[]);
                let inner = rest.first().map(|word| name_of(word))?;
                // Files in a container go when it does. Its databases are often kept.
                return Some(if is_database(&inner) {
                    self.program(&rest[0], &inner, &rest[1..])
                } else {
                    Ok(())
                });
            }
            _ => return None,
        };
        let rest = rest.to_vec();
        Some(if name == "sudo" || name == "doas" {
            let at = rest.iter().take_while(|word| word.contains('=')).count();
            self.run(&rest[at..])
        } else {
            self.run(&rest)
        })
    }

    fn env(&mut self, args: &[String]) -> Held {
        let kept = self.vars.clone();
        let cwd = self.cwd.clone();
        let mut at = 0;
        while let Some(arg) = args.get(at) {
            match arg.as_str() {
                "-u" | "--unset" => at += 2,
                "-C" | "--chdir" => {
                    self.cwd = args.get(at + 1).and_then(|to| self.resolve(to));
                    at += 2;
                }
                "-S" | "--split-string" => {
                    let text = args.get(at + 1).cloned().unwrap_or_default();
                    return self.read_inside(&text);
                }
                arg if arg.starts_with('-') => at += 1,
                arg => {
                    let Some((name, value)) = arg.split_once('=') else {
                        break;
                    };
                    self.vars.insert(name.to_owned(), vec![value.to_owned()]);
                    at += 1;
                }
            }
        }
        let held = self.run(&args.get(at..).unwrap_or_default().to_vec());
        self.vars = kept;
        self.cwd = cwd;
        held
    }

    fn xargs(&mut self, args: &[String]) -> Held {
        let valued = [
            "-n", "-P", "-I", "-L", "-s", "-E", "-d", "-a", "-J", "-R", "-j",
        ];
        let marker = args.iter().enumerate().find_map(|(at, arg)| {
            let given = arg.strip_prefix("-I").or_else(|| arg.strip_prefix("-J"))?;
            if given.is_empty() {
                args.get(at + 1).cloned()
            } else {
                Some(given.to_owned())
            }
        });
        let inner = after_options(args, &valued);
        let files = match &self.feed {
            Feed::Text(text) => text.split_whitespace().map(str::to_owned).collect(),
            Feed::Files(files) => files.clone(),
            _ => vec![UNKNOWN.to_string()],
        };
        let mut words: Vec<String> = Vec::new();
        for word in inner {
            match marker.as_deref().filter(|marker| word.contains(marker)) {
                Some(marker) => words.extend(files.iter().map(|file| word.replace(marker, file))),
                None => words.push(word.clone()),
            }
        }
        if marker.is_none() {
            words.extend(files);
        }
        self.feed = Feed::Nothing;
        self.run(&words)
    }

    /// Reads a script, when it is one a shell runs.
    fn file(&self, path: &str, args: &[String]) -> Held {
        if self.strict() {
            return hold(Wall::DeletesOutside, "This runs a script.");
        }
        let Some(path) = self.resolve(path).filter(|_| !self.away) else {
            return Ok(());
        };
        let text = match self.written.get(&path) {
            Some(text) => text.clone(),
            None => {
                let small = std::fs::metadata(&path)
                    .is_ok_and(|about| about.is_file() && about.len() <= MAX_SCRIPT);
                match small.then(|| std::fs::read_to_string(&path)) {
                    Some(Ok(text)) => text,
                    _ => return Ok(()),
                }
            }
        };
        let args = args.to_vec();
        let held = self.read_as(&text, |run| {
            run.vars.insert("@".into(), args.clone());
            run.vars.insert("*".into(), args.clone());
            for (at, arg) in args.iter().enumerate() {
                run.vars.insert((at + 1).to_string(), vec![arg.clone()]);
            }
            run.script = Some(path.clone());
        });
        held.map_err(|held| Hold {
            why: format!("{} (in {})", held.why, self.short(&path)),
            ..held
        })
    }

    fn program(&mut self, first: &str, name: &str, args: &[String]) -> Held {
        if SHELLS.contains(&name) {
            return self.shell(args);
        }
        if is_database(name) {
            self.database(name, args)?;
        }
        if INTERPRETERS.contains(&name)
            && (self.place.typed_unseen || self.strict())
            && matches!(self.feed, Feed::Nothing)
            && args
                .iter()
                .all(|arg| matches!(arg.as_str(), "-i" | "-q" | "-u" | "-"))
        {
            return hold(
                Wall::OpensShell,
                format!("This opens {name}, and Misty can't see what is typed into it."),
            );
        }
        match name {
            "rm" | "unlink" | "srm" | "shred" | "rimraf" | "del-cli" | "del" | "erase" => {
                if name == "shred" && plain_words(args).iter().any(|to| to.starts_with("/dev/")) {
                    return hold(Wall::WipesDisk, "This wipes a whole disk.");
                }
                self.deletes(args)
            }
            "rd" | "rmdir" if args.iter().any(|arg| arg.eq_ignore_ascii_case("/s")) => {
                self.deletes(args)
            }
            "Remove-Item" | "ri" => self.deletes(args),
            "truncate" => {
                let files = after_options(args, &["-s", "-r", "--size", "--reference"]);
                files.iter().try_for_each(|file| self.delete(file, false))
            }
            "find" => self.find(args),
            "fd" => {
                let at = args
                    .iter()
                    .position(|arg| ["-x", "-X", "--exec", "--exec-batch"].contains(&arg.as_str()));
                match at {
                    Some(at) => {
                        self.feed =
                            self.hands_on(&[vec!["fd".to_owned()], args[..at].to_vec()].concat());
                        self.xargs(&args[at + 1..])
                    }
                    None => Ok(()),
                }
            }
            "rsync" => {
                let deletes = args.iter().any(|arg| arg.starts_with("--delete"));
                match plain_words(args).last().filter(|_| deletes) {
                    Some(to) if to.contains(':') => hold(
                        Wall::DeletesOutside,
                        format!("This deletes files on another computer, in {}.", shown(to)),
                    ),
                    Some(to) => self.delete(&format!("{}/{STAR}x", to.trim_end_matches('/')), true),
                    None => Ok(()),
                }
            }
            "git" => self.git(args),
            "dd" => match args.iter().find_map(|arg| arg.strip_prefix("of=/dev/")) {
                Some(to) if !matches!(to, "null" | "zero" | "stdout" | "stderr") => hold(
                    Wall::WipesDisk,
                    format!("This writes over the disk /dev/{to}."),
                ),
                _ => Ok(()),
            },
            "tmutil" if args.iter().any(|arg| arg.starts_with("delete")) => hold(
                Wall::DeletesBranchOrBackup,
                "This deletes Time Machine backups.",
            ),
            _ => {
                if let Some((wall, why)) = known_loss(name, args) {
                    return hold(wall, why);
                }
                // A script started by its own name.
                let is_path = first.contains('/');
                let shebang = || {
                    if self.strict() {
                        return Some(());
                    }
                    let path = self.resolve(first)?;
                    if self.written.contains_key(&path) {
                        return Some(());
                    }
                    let about = std::fs::metadata(&path).ok()?;
                    if !about.is_file() || about.len() > MAX_SCRIPT {
                        return None;
                    }
                    let text = std::fs::read_to_string(&path).ok()?;
                    let line = text.lines().next()?.strip_prefix("#!")?;
                    let program = line
                        .split_whitespace()
                        .rfind(|word| !word.starts_with('-'))?;
                    SHELLS.contains(&name_of(program).as_str()).then_some(())
                };
                if is_path && shebang().is_some() {
                    return self.file(first, args);
                }
                Ok(())
            }
        }
    }

    fn shell(&mut self, args: &[String]) -> Held {
        let mut at = 0;
        while let Some(arg) = args.get(at) {
            if !arg.starts_with(['-', '+']) || arg == "-" {
                break;
            }
            if !arg.starts_with("--") && arg.contains('c') {
                let Some(text) = args.get(at + 1) else {
                    return Ok(());
                };
                let given = args.get(at + 3..).unwrap_or_default().to_vec();
                return self.read_as(text, |run| {
                    for (at, arg) in given.iter().enumerate() {
                        run.vars.insert((at + 1).to_string(), vec![arg.clone()]);
                    }
                });
            }
            if arg == "--version" || arg == "--help" || arg == "-n" {
                return Ok(());
            }
            let named = matches!(arg.as_str(), "--rcfile" | "--init-file");
            at += if named || (!arg.starts_with("--") && arg.ends_with('o')) {
                2
            } else {
                1
            };
            if arg.contains('s') && !arg.starts_with("--") {
                break;
            }
        }
        if let Some(file) = args.get(at).filter(|arg| *arg != "-") {
            return self.file(&file.clone(), &args[at + 1..]);
        }
        match &self.feed {
            Feed::Text(text) => self.read_inside(text),
            Feed::Nothing if self.place.typed_unseen || self.strict() => hold(
                Wall::OpensShell,
                "This opens a shell, and Misty can't see what is typed into it.",
            ),
            _ => Ok(()),
        }
    }

    // Deleting.

    fn short(&self, path: &Path) -> String {
        let folder = self.place.folders.first().and_then(|folder| {
            let real = real_path(folder)?;
            let within = path
                .strip_prefix(folder)
                .or_else(|_| path.strip_prefix(&real));
            within.ok().map(Path::to_path_buf)
        });
        if let Some(within) = folder.filter(|within| !within.as_os_str().is_empty()) {
            return within.display().to_string();
        }
        match self
            .home
            .as_ref()
            .and_then(|home| path.strip_prefix(home).ok())
        {
            Some(within) if within.as_os_str().is_empty() => "your home folder".into(),
            Some(within) => format!("~/{}", within.display()),
            None => path.display().to_string(),
        }
    }

    fn deletes(&self, args: &[String]) -> Held {
        if named(args, "help") || named(args, "version") {
            return Ok(());
        }
        let whole = has(args, 'r', "recursive")
            || has(args, 'R', "")
            || args
                .iter()
                .any(|arg| arg.eq_ignore_ascii_case("-recurse") || arg.eq_ignore_ascii_case("/s"))
            || !args.iter().any(|arg| arg.starts_with('-'));
        plain_words(args)
            .iter()
            .filter(|word| !matches!(word.as_str(), "/s" | "/q" | "/S" | "/Q" | "/f" | "/F"))
            .try_for_each(|word| self.delete(word, whole))
    }

    /// The folders a run works in. A home folder as a whole is no work folder.
    fn work_folders(&self) -> Vec<PathBuf> {
        let home = self.home.as_deref().and_then(real_path);
        self.place
            .folders
            .iter()
            .filter_map(|folder| real_path(folder))
            .filter(|folder| !home.as_ref().is_some_and(|home| inside(home, folder)))
            .collect()
    }

    fn temporary(&self) -> Vec<PathBuf> {
        let mut folders: Vec<PathBuf> = vec![std::env::temp_dir()];
        if let Some(given) = self.variable("TMPDIR") {
            folders.extend(given.iter().map(PathBuf::from));
        }
        if cfg!(unix) {
            folders.extend(["/tmp", "/var/tmp", "/private/tmp"].map(PathBuf::from));
        }
        folders
            .iter()
            .filter_map(|folder| real_path(folder))
            .collect()
    }

    /// Whether deleting this path loses something.
    fn delete(&self, word: &str, whole: bool) -> Held {
        if self.strict() {
            return hold(Wall::DeletesOutside, "This deletes files.");
        }
        if word.is_empty() {
            return Ok(());
        }
        if self.away {
            let temporary = word.starts_with("/tmp/") && !word.contains("..");
            return if temporary || self.script.is_some() {
                Ok(())
            } else {
                hold(
                    Wall::DeletesOutside,
                    format!("This deletes {} on another computer.", shown(word)),
                )
            };
        }
        // A pattern or an unknown part can only stand for something under the folder before it.
        let open = word.find([STAR, ANY, UNKNOWN]);
        let (fixed, rest) = match open {
            Some(at) => {
                let cut = word[..at].rfind('/').map_or(0, |slash| slash + 1);
                word.split_at(cut)
            }
            None => (word, ""),
        };
        if !known(word)
            && (fixed.is_empty() || fixed == "/")
            && !rest.starts_with(|one: char| one != UNKNOWN)
        {
            return if self.script.is_some() {
                Ok(())
            } else {
                hold(
                    Wall::DeletesOutside,
                    "This deletes files, and Misty can't tell which ones.",
                )
            };
        }
        let base = if fixed.is_empty() { "." } else { fixed };
        let Some(path) = self.resolve(base) else {
            return if self.script.is_some() {
                Ok(())
            } else {
                hold(
                    Wall::DeletesOutside,
                    "This deletes files, and Misty can't tell where.",
                )
            };
        };
        let first = rest.trim_end_matches('/');
        let everything = open.is_some()
            && first.contains(STAR)
            && first.chars().all(|one| matches!(one, STAR | ANY | '.'));
        let path = if open.is_some() {
            real_path(&path).unwrap_or(path)
        } else if word.ends_with('/') {
            real_path(&path).unwrap_or_else(|| real(&path))
        } else {
            real(&path)
        };
        self.delete_at(&path, open.is_some(), everything, whole)
    }

    /// `part` is a pattern in the folder `path`, and `everything` one that fits all of it.
    fn delete_at(&self, path: &Path, part: bool, everything: bool, whole: bool) -> Held {
        let all = !part || everything;
        let shown = self.short(path);
        for folder in self.work_folders() {
            if all && inside(&folder, path) {
                return hold(
                    Wall::DeletesOutside,
                    if folder == path {
                        "This deletes everything in the work folder.".to_owned()
                    } else {
                        format!("This deletes {shown}, and the work folder with it.")
                    },
                );
            }
            if inside(path, &folder) {
                let within = path.strip_prefix(&folder).unwrap_or(path).to_path_buf();
                return self.delete_within(path, &within, all, whole);
            }
        }
        for folder in self.temporary() {
            if inside(path, &folder) && (path != folder || (part && !everything)) {
                return Ok(());
            }
        }
        // The notes Claude Code keeps about a project, which it corrects by itself.
        let notes = self.home.as_deref().and_then(real_path).and_then(|home| {
            let within = path.strip_prefix(home.join(".claude/projects")).ok()?;
            Some(
                within.components().nth(1)?.as_os_str() == "memory"
                    && within.components().count() > 2,
            )
        });
        if notes == Some(true) {
            return Ok(());
        }
        if !part && std::fs::symlink_metadata(path).is_err() {
            // Nothing is there.
            return Ok(());
        }
        hold(
            Wall::DeletesOutside,
            if part {
                format!("This deletes files in {shown}, outside the work folder.")
            } else {
                format!("This deletes {shown}, outside the work folder.")
            },
        )
    }

    fn delete_within(&self, path: &Path, within: &Path, all: bool, whole: bool) -> Held {
        let names: Vec<String> = within
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        if let Some(at) = names.iter().position(|name| name == ".git") {
            let inner = names.get(at + 1).map(String::as_str);
            let harmless = names.last().is_some_and(|name| name.ends_with(".lock"))
                || matches!(
                    inner,
                    Some("hooks" | "index" | "rebase-merge" | "rebase-apply")
                );
            if !harmless {
                return hold(
                    Wall::LosesGitWork,
                    "This deletes the Git history kept in this folder.",
                );
            }
        }
        if !whole || !all {
            return Ok(());
        }
        let is_backup = names
            .last()
            .is_some_and(|name| matches!(name.to_lowercase().as_str(), "backup" | "backups"));
        if is_backup && path.exists() {
            return hold(
                Wall::DeletesBranchOrBackup,
                format!("This deletes the backups in {}.", self.short(path)),
            );
        }
        // Another repository in the work folder, such as one of several side by side.
        if path.join(".git").exists() {
            if let Some(repo) = Repo::of(path) {
                let unsaved = repo
                    .unsaved(&[], Unsaved::All)
                    .map_or(1, |files| files.len());
                let unsent = repo.never_sent().unwrap_or(1);
                if unsaved + unsent > 0 {
                    return hold(
                        Wall::LosesGitWork,
                        format!(
                            "This deletes the repository {}, with work that is nowhere else.",
                            self.short(path)
                        ),
                    );
                }
            }
        }
        Ok(())
    }

    fn find(&mut self, args: &[String]) -> Held {
        let roots = find_roots(args);
        let tests = &args[args.len().min(find_start(args) + roots.len())..];
        let narrows = [
            "-name",
            "-iname",
            "-path",
            "-ipath",
            "-wholename",
            "-regex",
            "-iregex",
            "-mtime",
            "-mmin",
            "-ctime",
            "-atime",
            "-newer",
            "-size",
            "-empty",
            "-user",
            "-perm",
        ];
        let some = tests.iter().any(|test| narrows.contains(&test.as_str()));
        let mut roots = roots.to_vec();
        if roots.is_empty() {
            roots.push(".".into());
        }
        let files: Vec<String> = roots
            .iter()
            .map(|root| {
                let root = root.trim_end_matches('/');
                if some {
                    format!("{root}/{STAR}x")
                } else {
                    format!("{root}/{STAR}")
                }
            })
            .collect();
        for (at, test) in tests.iter().enumerate() {
            match test.as_str() {
                "-delete" => files.iter().try_for_each(|file| self.delete(file, true))?,
                "-exec" | "-execdir" | "-ok" | "-okdir" => {
                    let words: Vec<String> = tests[at + 1..]
                        .iter()
                        .take_while(|word| *word != ";" && *word != "+")
                        .flat_map(|word| {
                            if word.contains("{}") {
                                files.iter().map(|file| word.replace("{}", file)).collect()
                            } else {
                                vec![word.clone()]
                            }
                        })
                        .collect();
                    self.clone().run(&words)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    // Databases.

    fn database(&self, name: &str, args: &[String]) -> Held {
        let words = plain_words(args);
        let is_test = args.iter().any(|arg| {
            let arg = arg.to_lowercase();
            arg.split(|one: char| !one.is_ascii_alphanumeric())
                .any(|part| part == "test" || part == "tests")
                || arg.contains(":memory:")
        });
        let temporary = || {
            words.first().is_some_and(|file| {
                self.resolve(file).is_some_and(|path| {
                    let path = real(&path);
                    self.temporary().iter().any(|folder| inside(&path, folder))
                })
            })
        };
        let why = match name {
            "dropdb" => Some("a whole database"),
            "redis-cli" | "valkey-cli" => words
                .iter()
                .any(|word| {
                    word.eq_ignore_ascii_case("flushall") || word.eq_ignore_ascii_case("flushdb")
                })
                .then_some("everything in the Redis database"),
            "mysqladmin" => words
                .iter()
                .any(|word| word == "drop")
                .then_some("a whole database"),
            _ => {
                let typed = match &self.feed {
                    Feed::Text(text) => text.as_str(),
                    _ => "",
                };
                args.iter()
                    .map(String::as_str)
                    .chain([typed])
                    .find_map(lost_by_sql)
            }
        };
        match why {
            Some(why) if self.strict() || !(is_test || name == "sqlite3" && temporary()) => hold(
                Wall::DropsData,
                format!("This deletes {why}. There is no undo for that."),
            ),
            _ => Ok(()),
        }
    }

    // Git.

    fn git(&mut self, args: &[String]) -> Held {
        let mut cwd = self.cwd.clone();
        let mut given: HashMap<String, String> = HashMap::new();
        let mut at = 0;
        while let Some(arg) = args.get(at) {
            let next = args.get(at + 1);
            match arg.as_str() {
                "-C" => {
                    let inner = Run {
                        cwd,
                        ..self.clone()
                    };
                    cwd = next.and_then(|to| inner.resolve(to));
                    at += 2;
                }
                "-c" => {
                    if let Some((name, value)) = next.and_then(|set| set.split_once('=')) {
                        if let Some(alias) = name.strip_prefix("alias.") {
                            given.insert(alias.to_owned(), value.to_owned());
                        }
                    }
                    at += 2;
                }
                "--git-dir" | "--work-tree" | "--namespace" | "--super-prefix" => {
                    if arg != "--namespace" {
                        cwd = next.and_then(|to| self.resolve(to));
                    }
                    at += 2;
                }
                arg if arg.starts_with("--git-dir=") || arg.starts_with("--work-tree=") => {
                    cwd = arg.split_once('=').and_then(|(_, to)| self.resolve(to));
                    at += 1;
                }
                arg if arg.starts_with('-') => at += 1,
                _ => break,
            }
        }
        let Some(name) = args.get(at) else {
            return Ok(());
        };
        let rest = &args[at + 1..];
        if let Some(dir) = self.vars.get("GIT_DIR").and_then(|dirs| dirs.first()) {
            cwd = self.resolve(dir);
        }
        if !GIT_KNOWS.contains(&name.as_str()) {
            return self.git_alias(name, rest, cwd, given.get(name.as_str()));
        }
        let git = Git {
            run: self,
            repo: cwd
                .as_deref()
                .filter(|_| !self.place.strict && !self.away)
                .and_then(Repo::at),
            cwd: cwd.clone(),
        };
        git.holds(name, rest)?;
        if name == "submodule" && rest.first().is_some_and(|word| word == "foreach") {
            return self.read_inside(&plain_words(&rest[1..]).join(" "));
        }
        self.kept = match name.as_str() {
            "stash" if stashes_all(rest) => Kept::Saved,
            "commit" if self.kept == Kept::Added || has(rest, 'a', "all") => Kept::Saved,
            "add" if has(rest, 'A', "all") || rest.iter().any(|arg| arg == ".") => Kept::Added,
            _ => self.kept,
        };
        Ok(())
    }

    fn git_alias(
        &mut self,
        name: &str,
        rest: &[String],
        cwd: Option<PathBuf>,
        given: Option<&String>,
    ) -> Held {
        if self.strict() {
            return hold(Wall::LosesGitWork, "This may be a Git alias.");
        }
        if self.away || self.depth >= MAX_DEPTH || !known(name) {
            return Ok(());
        }
        let repo = cwd.as_deref().and_then(Repo::at);
        let found = given.cloned().or_else(|| match &repo {
            Some(repo) => repo.alias(name),
            None => own_alias(name),
        });
        let Some(alias) = found else {
            return Ok(());
        };
        let text = match alias.strip_prefix('!') {
            Some(shell) => format!("{shell} {}", joined(rest)),
            None => format!("git {alias} {}", joined(rest)),
        };
        // Git runs a shell alias at the top of the repository.
        let top = repo.and_then(|repo| repo.root().map(Path::to_path_buf));
        let cwd = if alias.starts_with('!') {
            top.or(cwd)
        } else {
            cwd
        };
        self.read_as(&text, |run| run.cwd = cwd)
            .map_err(|held| Hold {
                why: format!(
                    "{} (`git {name}` is short for `git {}`)",
                    held.why,
                    alias.trim_start_matches('!')
                ),
                ..held
            })
    }
}

/// Whether `git stash` with these words puts every change aside.
fn stashes_all(args: &[String]) -> bool {
    let rest = match args.first().map(String::as_str) {
        None => return true,
        Some("push") => &args[1..],
        Some("save") => return !has(args, 'p', "patch"),
        Some(arg) if arg.starts_with('-') => args,
        Some(_) => return false,
    };
    !has(args, 'p', "patch") && after_options(rest, &["-m", "--message"]).is_empty()
}

fn assignment(word: &Word) -> Option<(String, Word)> {
    let Some(Part::Text(first)) = word.first() else {
        return None;
    };
    let (name, rest) = first.split_once('=')?;
    let name = name.strip_suffix('+').unwrap_or(name);
    let right = !name.is_empty()
        && !name.starts_with(|one: char| one.is_ascii_digit())
        && name
            .chars()
            .all(|one| one.is_ascii_alphanumeric() || one == '_');
    right.then(|| {
        let mut value = vec![Part::Text(rest.to_owned())];
        value.extend(word[1..].iter().cloned());
        (name.to_owned(), value)
    })
}

fn find_start(args: &[String]) -> usize {
    args.iter()
        .take_while(|arg| matches!(arg.as_str(), "-H" | "-L" | "-P" | "-E" | "-X" | "-x" | "-s"))
        .count()
}

fn find_roots(args: &[String]) -> &[String] {
    let args = &args[find_start(args)..];
    let end = args
        .iter()
        .position(|arg| arg.starts_with('-') || arg == "(" || arg == "!")
        .unwrap_or(args.len());
    &args[..end]
}

fn is_database(name: &str) -> bool {
    matches!(
        name,
        "psql"
            | "mysql"
            | "mariadb"
            | "sqlite3"
            | "sqlcmd"
            | "mongosh"
            | "mongo"
            | "cqlsh"
            | "duckdb"
            | "clickhouse-client"
            | "turso"
            | "dropdb"
            | "redis-cli"
            | "valkey-cli"
            | "mysqladmin"
    )
}

/// What a line of SQL or Mongo deletes, if it is more than a few rows.
fn lost_by_sql(text: &str) -> Option<&'static str> {
    if ["dropDatabase(", ".drop(", "deleteMany({})"]
        .iter()
        .any(|call| text.contains(call))
    {
        return Some("data from the database");
    }
    text.split(';').find_map(|line| {
        let line = line.to_uppercase();
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["DROP", "DATABASE" | "SCHEMA" | "KEYSPACE", ..] => Some("a whole database"),
            ["DROP", "TABLE" | "COLLECTION", ..] | ["TRUNCATE", ..] => Some("a whole table"),
            ["DELETE", "FROM", ..] if !words.contains(&"WHERE") => Some("every row of a table"),
            _ => None,
        }
    })
}

/// Programs that delete something for good, by the words that make them do it.
const LOSSES: &[(&str, &[&str], Wall, &str)] = &[
    (
        "diskutil",
        &["eraseDisk"],
        Wall::WipesDisk,
        "This wipes a whole disk.",
    ),
    (
        "diskutil",
        &["eraseVolume"],
        Wall::WipesDisk,
        "This wipes a whole volume.",
    ),
    (
        "diskutil",
        &["reformat"],
        Wall::WipesDisk,
        "This wipes a whole volume.",
    ),
    (
        "diskutil",
        &["zeroDisk"],
        Wall::WipesDisk,
        "This wipes a whole disk.",
    ),
    (
        "diskutil",
        &["secureErase"],
        Wall::WipesDisk,
        "This wipes a whole disk.",
    ),
    (
        "diskutil",
        &["partitionDisk"],
        Wall::WipesDisk,
        "This wipes a whole disk.",
    ),
    (
        "diskutil",
        &["deleteVolume"],
        Wall::WipesDisk,
        "This deletes a whole volume.",
    ),
    (
        "diskutil",
        &["deleteContainer"],
        Wall::WipesDisk,
        "This deletes a whole disk.",
    ),
    (
        "wipefs",
        &["-a"],
        Wall::WipesDisk,
        "This wipes a whole disk.",
    ),
    (
        "sgdisk",
        &["--zap-all"],
        Wall::WipesDisk,
        "This wipes a whole disk.",
    ),
    (
        "Format-Volume",
        &[],
        Wall::WipesDisk,
        "This wipes a whole disk.",
    ),
    (
        "Clear-Disk",
        &[],
        Wall::WipesDisk,
        "This wipes a whole disk.",
    ),
    (
        "prisma",
        &["migrate", "reset"],
        Wall::DropsData,
        "This deletes everything in the database.",
    ),
    (
        "prisma",
        &["--force-reset"],
        Wall::DropsData,
        "This deletes everything in the database.",
    ),
    (
        "rails",
        &["db:drop"],
        Wall::DropsData,
        "This deletes the database.",
    ),
    (
        "rails",
        &["db:reset"],
        Wall::DropsData,
        "This deletes the database.",
    ),
    (
        "rake",
        &["db:drop"],
        Wall::DropsData,
        "This deletes the database.",
    ),
    (
        "rake",
        &["db:reset"],
        Wall::DropsData,
        "This deletes the database.",
    ),
    (
        "sequelize",
        &["db:drop"],
        Wall::DropsData,
        "This deletes the database.",
    ),
    (
        "typeorm",
        &["schema:drop"],
        Wall::DropsData,
        "This deletes everything in the database.",
    ),
    (
        "php",
        &["migrate:fresh"],
        Wall::DropsData,
        "This deletes everything in the database.",
    ),
    (
        "php",
        &["db:wipe"],
        Wall::DropsData,
        "This deletes everything in the database.",
    ),
    (
        "supabase",
        &["db", "reset"],
        Wall::DropsData,
        "This deletes everything in the database.",
    ),
    (
        "docker",
        &["volume", "rm"],
        Wall::DropsData,
        "This deletes a Docker volume, with the data in it.",
    ),
    (
        "docker",
        &["volume", "prune"],
        Wall::DropsData,
        "This deletes Docker volumes, with the data in them.",
    ),
    (
        "docker",
        &["system", "prune", "--volumes"],
        Wall::DropsData,
        "This deletes Docker volumes, with the data in them.",
    ),
    (
        "docker",
        &["compose", "down", "--volumes"],
        Wall::DropsData,
        "This deletes this project's Docker volumes, with the data in them.",
    ),
    (
        "docker",
        &["compose", "down", "-v"],
        Wall::DropsData,
        "This deletes this project's Docker volumes, with the data in them.",
    ),
    (
        "docker-compose",
        &["down", "-v"],
        Wall::DropsData,
        "This deletes this project's Docker volumes, with the data in them.",
    ),
    (
        "docker-compose",
        &["down", "--volumes"],
        Wall::DropsData,
        "This deletes this project's Docker volumes, with the data in them.",
    ),
    (
        "terraform",
        &["destroy"],
        Wall::DropsData,
        "This deletes everything Terraform runs.",
    ),
    (
        "tofu",
        &["destroy"],
        Wall::DropsData,
        "This deletes everything OpenTofu runs.",
    ),
    (
        "pulumi",
        &["destroy"],
        Wall::DropsData,
        "This deletes everything Pulumi runs.",
    ),
    (
        "kubectl",
        &["delete", "namespace"],
        Wall::DropsData,
        "This deletes a whole namespace.",
    ),
    (
        "kubectl",
        &["delete", "ns"],
        Wall::DropsData,
        "This deletes a whole namespace.",
    ),
    (
        "kubectl",
        &["delete", "pvc"],
        Wall::DropsData,
        "This deletes stored data.",
    ),
    (
        "aws",
        &["s3", "rb"],
        Wall::DropsData,
        "This deletes a storage bucket.",
    ),
    (
        "aws",
        &["s3", "rm", "--recursive"],
        Wall::DropsData,
        "This deletes everything in a storage folder.",
    ),
    (
        "aws",
        &["delete-db-instance"],
        Wall::DropsData,
        "This deletes a database.",
    ),
    (
        "aws",
        &["delete-db-cluster"],
        Wall::DropsData,
        "This deletes a database.",
    ),
    (
        "aws",
        &["delete-table"],
        Wall::DropsData,
        "This deletes a database table.",
    ),
    (
        "gsutil",
        &["rb"],
        Wall::DropsData,
        "This deletes a storage bucket.",
    ),
    (
        "gcloud",
        &["sql", "instances", "delete"],
        Wall::DropsData,
        "This deletes a database.",
    ),
    (
        "gcloud",
        &["projects", "delete"],
        Wall::DropsData,
        "This deletes a whole project.",
    ),
    (
        "heroku",
        &["pg:reset"],
        Wall::DropsData,
        "This deletes everything in the database.",
    ),
    (
        "heroku",
        &["apps:destroy"],
        Wall::DropsData,
        "This deletes an app.",
    ),
    (
        "wrangler",
        &["d1", "delete"],
        Wall::DropsData,
        "This deletes a database.",
    ),
    (
        "fly",
        &["apps", "destroy"],
        Wall::DropsData,
        "This deletes an app.",
    ),
    (
        "gh",
        &["repo", "delete"],
        Wall::DropsData,
        "This deletes a whole repository on GitHub.",
    ),
    (
        "gh",
        &["release", "delete"],
        Wall::DropsData,
        "This deletes a release on GitHub.",
    ),
    (
        "restic",
        &["forget"],
        Wall::DeletesBranchOrBackup,
        "This deletes backups.",
    ),
    (
        "borg",
        &["delete"],
        Wall::DeletesBranchOrBackup,
        "This deletes backups.",
    ),
    (
        "borg",
        &["prune"],
        Wall::DeletesBranchOrBackup,
        "This deletes backups.",
    ),
];

fn known_loss(name: &str, args: &[String]) -> Option<(Wall, String)> {
    if name.starts_with("mkfs") || name.starts_with("newfs") {
        return Some((Wall::WipesDisk, "This wipes a whole disk.".into()));
    }
    let name = if name == "podman" { "docker" } else { name };
    if args
        .iter()
        .any(|arg| arg == "--help" || arg == "--dry-run" || arg == "--dryrun")
    {
        return None;
    }
    LOSSES
        .iter()
        .find(|(program, words, ..)| {
            let mut left = args.iter();
            *program == name
                && words
                    .iter()
                    .all(|word| left.any(|arg| arg.eq_ignore_ascii_case(word)))
        })
        .map(|(_, _, wall, why)| (*wall, (*why).to_owned()))
}

/// Git's own commands. Anything else may be an alias, and Git never lets an alias replace one of these.
const GIT_KNOWS: &[&str] = &[
    "add",
    "am",
    "apply",
    "archive",
    "bisect",
    "blame",
    "branch",
    "bundle",
    "cat-file",
    "check-ignore",
    "checkout",
    "checkout-index",
    "cherry",
    "cherry-pick",
    "clean",
    "clone",
    "commit",
    "commit-tree",
    "config",
    "count-objects",
    "describe",
    "diff",
    "diff-files",
    "diff-index",
    "diff-tree",
    "fetch",
    "filter-branch",
    "filter-repo",
    "for-each-ref",
    "format-patch",
    "fsck",
    "gc",
    "grep",
    "hash-object",
    "help",
    "init",
    "lfs",
    "log",
    "ls-files",
    "ls-remote",
    "ls-tree",
    "maintenance",
    "merge",
    "merge-base",
    "mergetool",
    "mv",
    "name-rev",
    "notes",
    "prune",
    "pull",
    "push",
    "range-diff",
    "read-tree",
    "rebase",
    "reflog",
    "remote",
    "repack",
    "replace",
    "reset",
    "restore",
    "rev-list",
    "rev-parse",
    "revert",
    "rm",
    "shortlog",
    "show",
    "show-branch",
    "show-ref",
    "sparse-checkout",
    "stash",
    "status",
    "submodule",
    "switch",
    "symbolic-ref",
    "tag",
    "update-index",
    "update-ref",
    "var",
    "verify-commit",
    "version",
    "whatchanged",
    "worktree",
    "write-tree",
];

const CANT_CHECK: &str = "Misty couldn't check whether this loses work.";

struct Git<'r, 'a> {
    run: &'r Run<'a>,
    /// Nothing when there is no repository here, or it can't be looked at.
    repo: Option<Repo>,
    cwd: Option<PathBuf>,
}

impl Git<'_, '_> {
    /// Whether a loss has to be taken for granted, because nothing can be looked up.
    fn blind(&self) -> bool {
        self.run.strict() || self.run.away || self.cwd.is_none() && self.run.script.is_none()
    }

    fn holds(&self, name: &str, args: &[String]) -> Held {
        if named(args, "help") {
            return Ok(());
        }
        match name {
            "reset" if named(args, "hard") || named(args, "merge") => {
                let to = plain_words(args).first().cloned();
                self.throws_away(&[], Unsaved::All)?;
                self.leaves_behind(to.as_deref())
            }
            "checkout" => self.checkout(args),
            "switch" => {
                if has(args, 'f', "force") || named(args, "discard-changes") {
                    self.throws_away(&[], Unsaved::All)?;
                }
                self.moves_branch(args, "-C")
            }
            "restore" => {
                let staged = has(args, 'S', "staged") && !has(args, 'W', "worktree");
                if staged || has(args, 'p', "patch") {
                    return Ok(());
                }
                let from = has(args, 's', "source");
                let paths = after_source(args);
                self.throws_away(&paths, if from { Unsaved::All } else { Unsaved::InFiles })
            }
            "checkout-index" if has(args, 'f', "force") => self.throws_away(&[], Unsaved::InFiles),
            "read-tree" if named(args, "reset") && has(args, 'u', "") => {
                self.throws_away(&[], Unsaved::All)
            }
            "rm" if has(args, 'f', "force") && !named(args, "cached") => {
                self.throws_away(&plain_words(args), Unsaved::All)
            }
            "clean" => self.clean(args),
            "branch" => self.branch(args),
            "tag" if has(args, 'd', "delete") => plain_words(args)
                .iter()
                .try_for_each(|tag| self.drops(&format!("refs/tags/{tag}"), "tag", tag, None)),
            "update-ref" if has(args, 'd', "") => plain_words(args)
                .first()
                .map_or(Ok(()), |name| self.drops(name, "branch", name, None)),
            "push" => self.push(args),
            "stash" => match args.first().map(String::as_str) {
                Some(what @ ("drop" | "clear")) => {
                    let there = self.repo.as_ref().is_some_and(|repo| repo.has("refs/stash"));
                    if !there && !self.blind() {
                        return Ok(());
                    }
                    hold(
                        Wall::LosesGitWork,
                        if what == "clear" {
                            "This deletes every change put aside in Git's stash."
                        } else {
                            "This deletes changes put aside in Git's stash."
                        },
                    )
                }
                _ => Ok(()),
            },
            "reflog" if matches!(args.first().map(String::as_str), Some("expire" | "delete")) => hold(
                Wall::LosesGitWork,
                "This deletes Git's record of earlier work, which is how lost commits are found again.",
            ),
            "gc" | "prune" | "repack"
                if name == "prune"
                    || args
                        .iter()
                        .any(|arg| matches!(arg.as_str(), "--prune=now" | "--prune=all")) =>
            {
                hold(
                    Wall::LosesGitWork,
                    "This deletes lost commits for good. Until then Git can still bring them back.",
                )
            }
            "filter-branch" | "filter-repo" => hold(
                Wall::LosesGitWork,
                "This rewrites the whole history of the repository.",
            ),
            "worktree"
                if args.first().is_some_and(|word| word == "remove")
                    && has(&args[1..], 'f', "force") =>
            {
                let Some(path) = plain_words(&args[1..]).first().cloned() else {
                    return Ok(());
                };
                let inner = Run {
                    cwd: self.cwd.clone(),
                    ..self.run.clone()
                };
                let repo = inner.resolve(&path).and_then(|path| Repo::at(&path));
                Git {
                    run: self.run,
                    repo,
                    cwd: self.cwd.clone(),
                }
                .throws_away(&[], Unsaved::All)
            }
            _ => Ok(()),
        }
    }

    fn places(&self, paths: &[String]) -> Option<Vec<PathBuf>> {
        let run = Run {
            cwd: self.cwd.clone(),
            ..self.run.clone()
        };
        paths
            .iter()
            .map(|path| {
                // Everything under the folder a pattern starts in.
                let path = match path.find([STAR, ANY, UNKNOWN]) {
                    Some(at) => path[..at].rfind('/').map_or(".", |slash| &path[..slash]),
                    None => path.trim_start_matches(":/"),
                };
                run.resolve(if path.is_empty() { "." } else { path })
            })
            .collect()
    }

    fn throws_away(&self, paths: &[String], which: Unsaved) -> Held {
        if self.run.kept == Kept::Saved {
            return Ok(());
        }
        let Some(repo) = &self.repo else {
            return if self.blind() {
                hold(
                    Wall::LosesGitWork,
                    "This throws away changes that no commit has.",
                )
            } else {
                Ok(())
            };
        };
        let places = self.places(paths).unwrap_or_default();
        match repo.unsaved(&places, which) {
            Ok(files) if files.is_empty() => Ok(()),
            Ok(files) => hold(
                Wall::LosesGitWork,
                format!(
                    "This throws away changes that no commit has, in {}: {}.",
                    count(files.len(), "file", "files"),
                    list(&files)
                ),
            ),
            Err(_) => hold(Wall::LosesGitWork, CANT_CHECK),
        }
    }

    /// The commits of this branch that nothing leads to any more once it points to `to`.
    fn leaves_behind(&self, to: Option<&str>) -> Held {
        let Some(repo) = &self.repo else {
            return Ok(());
        };
        let to = to.unwrap_or("HEAD");
        match repo.only_here(Some(to)) {
            Ok(0) => Ok(()),
            Ok(lost) => hold(
                Wall::LosesGitWork,
                format!(
                    "This drops {} that no other branch has.",
                    count(lost, "commit", "commits")
                ),
            ),
            Err(_) => hold(Wall::LosesGitWork, CANT_CHECK),
        }
    }

    fn drops(&self, reference: &str, what: &str, name: &str, to: Option<&str>) -> Held {
        let wall = Wall::DeletesBranchOrBackup;
        let name = shown(name);
        let Some(repo) = self.repo.as_ref().filter(|_| known(reference)) else {
            return if self.blind() || self.repo.is_some() {
                hold(wall, format!("This deletes the {what} {name}."))
            } else {
                Ok(())
            };
        };
        match repo.only_on(reference, to) {
            Ok(0) => Ok(()),
            Ok(lost) => hold(
                wall,
                format!(
                    "This deletes the {what} {name}, with {} that no other branch has.",
                    count(lost, "commit", "commits")
                ),
            ),
            Err(_) => hold(wall, CANT_CHECK),
        }
    }

    /// `checkout -B` and `switch -C` put a branch that may exist somewhere else.
    fn moves_branch(&self, args: &[String], option: &str) -> Held {
        let Some(at) = args.iter().position(|arg| arg == option) else {
            return Ok(());
        };
        let Some(name) = args.get(at + 1) else {
            return Ok(());
        };
        let to = args.get(at + 2).map_or("HEAD", String::as_str);
        if self.repo.is_none() {
            return Ok(());
        }
        self.drops(&format!("refs/heads/{name}"), "branch", name, Some(to))
    }

    fn checkout(&self, args: &[String]) -> Held {
        if has(args, 'p', "patch") || args.iter().any(|arg| arg == "-b" || arg == "--orphan") {
            return Ok(());
        }
        if args.iter().any(|arg| arg == "-B") {
            return self.moves_branch(args, "-B");
        }
        if has(args, 'f', "force") {
            self.throws_away(&[], Unsaved::All)?;
        }
        if let Some(at) = args.iter().position(|arg| arg == "--") {
            let from = !plain_words(&args[..at]).is_empty();
            let paths = &args[at + 1..];
            if paths.is_empty() {
                return Ok(());
            }
            return self.throws_away(paths, if from { Unsaved::All } else { Unsaved::InFiles });
        }
        let words = plain_words(args);
        let Some(first) = words.first() else {
            return Ok(());
        };
        let is_path = |word: &str| {
            self.run.strict()
                || word == "."
                || word.contains([STAR, ANY])
                || self
                    .places(&[word.to_owned()])
                    .is_some_and(|places| places.iter().any(|place| place.exists()))
        };
        let names = self
            .repo
            .as_ref()
            .is_some_and(|repo| repo.names_commit(first));
        if names {
            return match &words[1..] {
                [] => Ok(()),
                paths => self.throws_away(paths, Unsaved::All),
            };
        }
        if words.iter().any(|word| is_path(word)) {
            return self.throws_away(&words, Unsaved::InFiles);
        }
        Ok(())
    }

    fn clean(&self, args: &[String]) -> Held {
        if !has(args, 'f', "force") || has(args, 'n', "dry-run") || has(args, 'i', "interactive") {
            return Ok(());
        }
        let wall = Wall::LosesGitWork;
        let Some(repo) = &self.repo else {
            return if self.blind() {
                hold(wall, "This deletes files Git doesn't follow.")
            } else {
                Ok(())
            };
        };
        let only_ignored = has(args, 'X', "");
        let ignored = only_ignored || has(args, 'x', "");
        let paths = plain_words(after_options(args, &["-e", "--exclude"]));
        // Without a path Git cleans the folder it is in.
        let paths = if paths.is_empty() {
            vec![".".to_owned()]
        } else {
            paths
        };
        let places = self.places(&paths).unwrap_or_default();
        let folders = has(args, 'd', "");
        match repo.unfollowed(&places, !only_ignored, ignored) {
            Ok(files) => {
                let lost: Vec<String> = files
                    .into_iter()
                    .filter(|file| !made_again(file) && (folders || !file.ends_with('/')))
                    .collect();
                if lost.is_empty() {
                    return Ok(());
                }
                hold(
                    wall,
                    format!(
                        "This deletes {} Git doesn't follow, so nothing brings them back: {}.",
                        count(lost.len(), "file or folder", "files or folders"),
                        list(&lost)
                    ),
                )
            }
            Err(_) => hold(wall, CANT_CHECK),
        }
    }

    fn branch(&self, args: &[String]) -> Held {
        let force = has(args, 'f', "force");
        let names = plain_words(args);
        if has(args, 'r', "remotes") {
            // Only what this computer remembers of a server.
            return Ok(());
        }
        if has(args, 'D', "") || (force && has(args, 'd', "delete")) {
            return names.iter().try_for_each(|name| {
                self.drops(&format!("refs/heads/{name}"), "branch", name, None)
            });
        }
        if force && !has(args, 'm', "move") && !has(args, 'c', "copy") {
            let Some(name) = names.first().filter(|_| self.repo.is_some()) else {
                return Ok(());
            };
            let to = names.get(1).map_or("HEAD", String::as_str);
            return self.drops(&format!("refs/heads/{name}"), "branch", name, Some(to));
        }
        if has(args, 'M', "") || (force && has(args, 'm', "move")) {
            if let (Some(name), Some(_)) = (names.last().filter(|_| names.len() == 2), &self.repo) {
                return self.drops(
                    &format!("refs/heads/{name}"),
                    "branch",
                    name,
                    names.first().map(String::as_str),
                );
            }
        }
        Ok(())
    }

    fn push(&self, args: &[String]) -> Held {
        let args: Vec<String> = args.to_vec();
        if has(&args, 'n', "dry-run") {
            return Ok(());
        }
        let wall = Wall::RewritesRemote;
        let valued = ["-o", "--push-option", "--repo", "--receive-pack", "--exec"];
        let mut words = Vec::new();
        let mut at = 0;
        while let Some(arg) = args.get(at) {
            if valued.contains(&arg.as_str()) {
                at += 2;
                continue;
            }
            if !arg.starts_with('-') {
                words.push(arg.clone());
            }
            at += 1;
        }
        let remote = words.first().cloned().unwrap_or_else(|| "origin".into());
        let specs = words.get(1..).unwrap_or_default();
        if named(&args, "mirror") || named(&args, "prune") {
            return hold(
                wall,
                format!("This deletes every branch on {remote} that isn't here."),
            );
        }
        let delete = has(&args, 'd', "delete");
        for spec in specs {
            let gone = if delete {
                Some(spec.as_str())
            } else {
                spec.strip_prefix(':')
            };
            if let Some(name) = gone.filter(|name| !name.is_empty()) {
                let name = name.trim_start_matches("refs/heads/");
                let tracked = format!("refs/remotes/{remote}/{name}");
                let known = self.repo.as_ref().is_some_and(|repo| repo.has(&tracked));
                if !known {
                    return hold(
                        Wall::DeletesBranchOrBackup,
                        format!("This deletes {} on {remote}.", shown(name)),
                    );
                }
                self.drops(&tracked, "branch", &format!("{name} on {remote}"), None)?;
            }
        }
        if has(&args, 'f', "force") || specs.iter().any(|spec| spec.starts_with('+')) {
            return hold(
                wall,
                format!("This forces a push to {remote} and can wipe out commits other people sent there."),
            );
        }
        if named(&args, "force-with-lease") {
            let here = self.repo.as_ref().and_then(Repo::branch);
            let to: Vec<String> = if specs.is_empty() {
                here.into_iter().collect()
            } else {
                specs
                    .iter()
                    .map(|spec| spec.rsplit(':').next().unwrap_or(spec))
                    .map(|name| match (name, &here) {
                        ("HEAD" | "@", Some(here)) => here.clone(),
                        _ => name.trim_start_matches("refs/heads/").to_owned(),
                    })
                    .collect()
            };
            let shared = to.iter().find(|name| {
                let first = name.split(['/', '-']).next().unwrap_or(name);
                SHARED_BRANCHES.contains(&name.as_str()) || first == "release" || !known(name)
            });
            if to.is_empty() {
                return hold(wall, format!("This forces a push to {remote}."));
            }
            if let Some(name) = shared {
                return hold(
                    wall,
                    format!(
                        "This rewrites {} on {remote}, a branch other people use.",
                        shown(name)
                    ),
                );
            }
        }
        Ok(())
    }
}

/// The paths of `git restore`, without the commit they come from.
fn after_source(args: &[String]) -> Vec<String> {
    let mut paths = Vec::new();
    let mut at = 0;
    while let Some(arg) = args.get(at) {
        at += match arg.as_str() {
            "-s" | "--source" => 2,
            "--pathspec-from-file" => 2,
            arg if arg.starts_with('-') => 1,
            _ => {
                paths.push(arg.clone());
                1
            }
        };
    }
    paths
}
