//! The steps that get a shared project ready on one computer, and the approval they need first.
//!
//! A teammate can change the steps, the scripts they run, and the files that tell agents what to start. So the
//! person approves exactly what they saw, and has to look again when any of it changed. Nothing here runs by itself.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncBufReadExt as _, AsyncRead, BufReader};
use tokio::sync::{mpsc, watch};

use super::{now_ms, read_json, save_json, Place, SetupStep, SharedWorkspace};
use crate::project::scrub;

pub(super) const APPROVAL: &str = "setup.json";
const STEP_LIMIT: Duration = Duration::from_secs(60 * 60);
const MOST_STEPS: usize = 20;
const MOST_ARGUMENTS: usize = 64;
const LONGEST_ARGUMENT: usize = 2_000;
const LONGEST_LINE: usize = 2_000;
const MOST_FILES: usize = 200;
const LARGEST_FILE: u64 = 4 * 1024 * 1024;

/// Files a program reads by itself, for steps that don't name them.
const READ_BY: &[(&str, &[&str])] = &[
    ("make", &["Makefile", "makefile", "GNUmakefile"]),
    ("just", &["justfile", "Justfile"]),
    ("task", &["Taskfile.yml", "Taskfile.yaml"]),
    ("mise", &["mise.toml", ".mise.toml"]),
    (
        "docker",
        &[
            "compose.yml",
            "compose.yaml",
            "docker-compose.yml",
            "docker-compose.yaml",
            "Dockerfile",
        ],
    ),
    ("python", &["setup.py"]),
    ("python3", &["setup.py"]),
    ("pip", &["setup.py"]),
    ("pip3", &["setup.py"]),
    ("rake", &["Rakefile"]),
    ("gradle", &["build.gradle", "build.gradle.kts"]),
];
const NODE: &[&str] = &["npm", "pnpm", "yarn", "bun", "npx", "corepack"];
/// Scripts Node's package managers run without being asked.
const NODE_BY_ITSELF: &[&str] = &[
    "preinstall",
    "install",
    "postinstall",
    "preprepare",
    "prepare",
    "postprepare",
    "prepublish",
];

/// What an agent starts, allows or loads by itself when it opens the folder.
const AGENT_FILES: &[&str] = &[
    ".mcp.json",
    ".claude/settings.json",
    ".claude/settings.local.json",
    ".codex/config.toml",
    ".codex/hooks.json",
    ".cursor/mcp.json",
    ".cursor/hooks.json",
    ".cursor/cli.json",
    ".gemini/settings.json",
    ".qwen/settings.json",
    ".grok/settings.json",
    ".factory/settings.json",
    ".factory/mcp.json",
    ".kiro/settings/mcp.json",
    ".github/copilot/settings.json",
    ".copilot/mcp-config.json",
    "opencode.json",
    "opencode.jsonc",
];
const AGENT_FOLDERS: &[&str] = &[
    ".claude/hooks",
    ".codex/hooks",
    ".codex/rules",
    ".cursor/hooks",
    ".opencode/plugin",
    ".opencode/plugins",
    ".opencode/tool",
    ".opencode/tools",
    ".kiro/hooks",
];

const SHELLS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "dash",
    "ksh",
    "fish",
    "csh",
    "tcsh",
    "cmd",
    "cmd.exe",
    "powershell",
    "powershell.exe",
    "pwsh",
    "pwsh.exe",
];

/// What the person approved, and how far the steps got.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Approval {
    version: u64,
    fingerprint: String,
    /// Each file's own mark, to say which of them changed.
    files: BTreeMap<String, String>,
    done: usize,
    approved_at_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepView {
    pub argv: Vec<String>,
    pub done: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupView {
    pub ready: bool,
    pub version: u64,
    pub steps: Vec<StepView>,
    pub review_files: Vec<String>,
    pub changed_files: Vec<String>,
    pub changed: bool,
    pub running: bool,
    pub fingerprint: String,
}

/// A step's program and arguments, or why Misty won't run it.
pub fn checked_step(root: &Path, step: &SetupStep) -> Result<(OsString, Vec<String>), String> {
    let Some((program, arguments)) = step.argv.split_first() else {
        return Err("One of the setup steps is empty.".into());
    };
    let shown = step.argv.join(" ");
    let fine = step.argv.len() <= MOST_ARGUMENTS
        && !program.trim().is_empty()
        && !program.starts_with('-')
        && step
            .argv
            .iter()
            .all(|word| word.len() <= LONGEST_ARGUMENT && !word.contains(['\0', '\n', '\r']));
    if !fine {
        return Err("One of the setup steps isn\u{2019}t a command Misty can run.".into());
    }
    let named = |word: &str| {
        word.rsplit(['/', '\\'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    if matches!(named(program).as_str(), "sudo" | "doas" | "su" | "runas") {
        return Err(format!(
            "Misty doesn\u{2019}t run setup steps as an administrator: {shown}"
        ));
    }
    // A line for a shell can hide anything, so a shell may only run a script that is in the project.
    let mut in_shell = false;
    for word in &step.argv {
        if in_shell && runs_a_line(word) {
            return Err(format!(
                "Misty doesn\u{2019}t run a line of shell code as a setup step. Put it in a script in the project instead: {shown}"
            ));
        }
        in_shell |= SHELLS.contains(&named(word).as_str());
    }
    if !program.contains(['/', '\\']) {
        return Ok((program.into(), arguments.to_vec()));
    }
    let inside = Path::new(program)
        .components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    let file = root.join(program);
    let real = file.canonicalize().ok().zip(root.canonicalize().ok());
    match real {
        Some((real, root)) if inside && real.starts_with(&root) && real.is_file() => {
            Ok((real.into_os_string(), arguments.to_vec()))
        }
        _ => Err(format!(
            "The setup step {shown} starts a program that isn\u{2019}t in the project."
        )),
    }
}

fn runs_a_line(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    let short = lower
        .strip_prefix('-')
        .is_some_and(|flags| !flags.starts_with('-') && flags.len() <= 6 && flags.contains('c'));
    short
        || matches!(lower.as_str(), "/c" | "/k" | "--command" | "--init-command")
        || lower.starts_with("--command=")
        || lower.starts_with("-com")
        || lower.starts_with("-enc")
}

fn mark(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// What a file holds, without following a link out of the project.
fn mark_file(root: &Path, path: &str) -> Option<String> {
    let full = root.join(path);
    let about = std::fs::symlink_metadata(&full).ok()?;
    if about.is_symlink() {
        let to = std::fs::read_link(&full).ok()?;
        let inside = full.canonicalize().ok()?;
        let held = inside
            .starts_with(root.canonicalize().ok()?)
            .then(|| std::fs::read(&inside).ok())
            .flatten()
            .unwrap_or_default();
        return Some(mark(
            &[to.to_string_lossy().as_bytes(), b"\0", held.as_slice()].concat(),
        ));
    }
    if !about.is_file() {
        return None;
    }
    if about.len() > LARGEST_FILE {
        return Some(format!("{} bytes", about.len()));
    }
    Some(mark(&std::fs::read(&full).ok()?))
}

/// Only the scripts that would run. A new dependency alone isn't a reason to ask again.
fn mark_package_scripts(root: &Path, called: &[String]) -> Option<String> {
    let text = std::fs::read(root.join("package.json")).ok()?;
    let package: Value = serde_json::from_slice(&text).ok()?;
    let mut scripts = BTreeMap::new();
    for name in NODE_BY_ITSELF
        .iter()
        .copied()
        .chain(called.iter().map(String::as_str))
    {
        for name in [name.to_owned(), format!("pre{name}"), format!("post{name}")] {
            if let Some(script) = package["scripts"][name.as_str()].as_str() {
                scripts.insert(name, script.to_owned());
            }
        }
    }
    (!scripts.is_empty()).then(|| mark(format!("{scripts:?}").as_bytes()))
}

/// The files the steps run, and the ones agents obey by themselves, each with a mark of what it holds.
fn reviewed(root: &Path, steps: &[SetupStep]) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    let mut add = |path: &str| {
        if files.len() < MOST_FILES && !files.contains_key(path) {
            if let Some(mark) = mark_file(root, path) {
                files.insert(path.to_owned(), mark);
            }
        }
    };
    for step in steps {
        for word in &step.argv {
            let path = word.trim_start_matches("./");
            let inside = !path.is_empty()
                && Path::new(path)
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)));
            if inside && root.join(path).is_file() {
                add(path);
            }
        }
        for word in &step.argv {
            for (program, reads) in READ_BY {
                if word == program {
                    reads.iter().for_each(|path| add(path));
                }
            }
        }
    }
    AGENT_FILES.iter().for_each(|path| add(path));
    for folder in AGENT_FOLDERS {
        for path in files_in(root, folder) {
            add(&path);
        }
    }
    let node = steps
        .iter()
        .any(|step| step.argv.iter().any(|word| NODE.contains(&word.as_str())));
    if node {
        let called: Vec<String> = steps.iter().flat_map(|step| step.argv.clone()).collect();
        // Named in a step, the whole file counts already.
        if !files.contains_key("package.json") {
            if let Some(mark) = mark_package_scripts(root, &called) {
                files.insert("package.json".into(), mark);
            }
        }
    }
    files
}

fn files_in(root: &Path, folder: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut open = vec![(folder.to_owned(), 0)];
    while let Some((folder, depth)) = open.pop() {
        for entry in std::fs::read_dir(root.join(&folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = format!("{folder}/{}", entry.file_name().to_string_lossy());
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && depth < 4 => open.push((path, depth + 1)),
                Ok(kind) if !kind.is_dir() => found.push(path),
                _ => {}
            }
            if found.len() >= MOST_FILES {
                return found;
            }
        }
    }
    found.sort();
    found
}

fn fingerprint(workspace: &SharedWorkspace, files: &BTreeMap<String, String>) -> String {
    let steps: Vec<&Vec<String>> = workspace.setup.iter().map(|step| &step.argv).collect();
    mark(
        serde_json::json!({ "version": workspace.setup_version, "steps": steps, "files": files })
            .to_string()
            .as_bytes(),
    )
}

/// What there is to approve, and what became of it.
pub fn look(place: &Place, root: &Path, workspace: &SharedWorkspace) -> SetupView {
    let files = reviewed(root, &workspace.setup);
    let print = fingerprint(workspace, &files);
    let approval: Option<Approval> = read_json(&place.file(APPROVAL));
    let approved = approval
        .as_ref()
        .filter(|approval| approval.fingerprint == print);
    let done = approved.map_or(0, |approval| approval.done);
    let nothing = workspace.setup.is_empty() && files.is_empty();
    let changed_files = match &approval {
        Some(before) if approved.is_none() => files
            .iter()
            .filter(|(path, mark)| before.files.get(*path) != Some(*mark))
            .map(|(path, _)| path.clone())
            .chain(
                before
                    .files
                    .keys()
                    .filter(|path| !files.contains_key(*path))
                    .cloned(),
            )
            .collect(),
        _ => Vec::new(),
    };
    SetupView {
        ready: nothing || (approved.is_some() && done >= workspace.setup.len()),
        version: workspace.setup_version,
        steps: workspace
            .setup
            .iter()
            .enumerate()
            .map(|(at, step)| StepView {
                argv: step.argv.clone(),
                done: at < done,
            })
            .collect(),
        review_files: files.into_keys().collect(),
        changed_files,
        changed: approval.is_some() && approved.is_none() && !nothing,
        running: false,
        fingerprint: print,
    }
}

/// Keeps the person's approval of exactly what they were shown.
pub fn approve(
    place: &Place,
    root: &Path,
    workspace: &SharedWorkspace,
    shown: &str,
) -> Result<(), String> {
    if workspace.setup.len() > MOST_STEPS {
        return Err("This workspace has too many setup steps.".into());
    }
    for step in &workspace.setup {
        checked_step(root, step)?;
    }
    let files = reviewed(root, &workspace.setup);
    let print = fingerprint(workspace, &files);
    if print != shown {
        return Err(
            "The setup changed while you looked at it. Look at it again, then run it.".into(),
        );
    }
    let before: Option<Approval> = read_json(&place.file(APPROVAL));
    // Going on after a step failed starts with that step.
    let done = before
        .filter(|before| before.fingerprint == print && before.done < workspace.setup.len())
        .map_or(0, |before| before.done);
    save_json(
        &place.file(APPROVAL),
        &Approval {
            version: workspace.setup_version,
            fingerprint: print,
            files,
            done,
            approved_at_ms: now_ms(),
        },
    )
}

/// How many steps are done under the approval that still counts.
pub fn done(place: &Place) -> usize {
    read_json::<Approval>(&place.file(APPROVAL)).map_or(0, |approval| approval.done)
}

fn is_agent_config_path(path: &str) -> bool {
    let normalized = path.replace('\\', "/");
    AGENT_FILES.iter().any(|file| *file == normalized)
        || AGENT_FOLDERS.iter().any(|folder| {
            normalized == *folder
                || normalized
                    .strip_prefix(folder)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
}

/// Marks a step done. A step may itself update non-agent setup files (such as a lockfile),
/// but newly created or modified agent config files (`.claude/settings.json`, `.mcp.json`,
/// `.claude/hooks/*`, `.codex/*`, etc.) are NEVER auto-approved so `look()` / `prepare_shared_turn()`
/// catches them and requires explicit owner re-approval.
pub fn step_done(
    place: &Place,
    root: &Path,
    workspace: &SharedWorkspace,
    step: usize,
) -> Result<(), String> {
    let Some(mut approval) = read_json::<Approval>(&place.file(APPROVAL)) else {
        return Err("The setup isn\u{2019}t approved.".into());
    };
    let current = reviewed(root, &workspace.setup);
    let mut next_files = BTreeMap::new();
    for (path, hash) in current {
        if !is_agent_config_path(&path) {
            next_files.insert(path, hash);
        }
    }
    for (path, hash) in &approval.files {
        if is_agent_config_path(path) {
            next_files.insert(path.clone(), hash.clone());
        }
    }
    approval.files = next_files;
    approval.fingerprint = fingerprint(workspace, &approval.files);
    approval.done = step + 1;
    save_json(&place.file(APPROVAL), &approval)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepEnd {
    Done,
    Failed(Option<i32>),
    Stopped,
}

async fn send_lines(from: impl AsyncRead + Unpin, to: mpsc::Sender<String>) {
    let mut lines = BufReader::new(from).split(b'\n');
    while let Ok(Some(line)) = lines.next_segment().await {
        let text = String::from_utf8_lossy(&line);
        // A progress bar redraws its line. Only what is left of it at the end counts.
        let text = text.trim_end().rsplit('\r').next().unwrap_or_default();
        let text: String = scrub::words(text).chars().take(LONGEST_LINE).collect();
        if to.send(text).await.is_err() {
            break;
        }
    }
}

/// Runs one approved step in the project's folder and hands on its output line by line.
pub async fn run_step(
    root: &Path,
    step: &SetupStep,
    env: Vec<(String, String)>,
    mut stop: watch::Receiver<bool>,
    mut on_line: impl FnMut(String),
) -> Result<StepEnd, String> {
    if *stop.borrow() {
        return Ok(StepEnd::Stopped);
    }
    let (program, arguments) = checked_step(root, step)?;
    let program = find_program(&program, &env, root)?;
    let mut command = tokio::process::Command::new(program);
    command
        .args(arguments)
        .current_dir(root)
        .env_clear()
        .envs(env)
        .env("CI", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    command.process_group(0);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child = command
        .spawn()
        .map_err(|error| format!("{} didn\u{2019}t start: {error}", step.argv.join(" ")))?;
    let (send, mut lines) = mpsc::channel(256);
    if let Some(out) = child.stdout.take() {
        tokio::spawn(send_lines(out, send.clone()));
    }
    if let Some(errors) = child.stderr.take() {
        tokio::spawn(send_lines(errors, send.clone()));
    }
    drop(send);
    let limit = tokio::time::sleep(STEP_LIMIT);
    tokio::pin!(limit);
    let mut open = true;
    let status = loop {
        tokio::select! {
            line = lines.recv(), if open => match line {
                Some(line) => on_line(line),
                None => open = false,
            },
            status = child.wait() => break status,
            () = &mut limit => {
                end(&mut child).await;
                return Err(format!("{} took longer than an hour.", step.argv.join(" ")));
            }
            changed = stop.changed() => {
                if changed.is_err() || *stop.borrow() {
                    end(&mut child).await;
                    return Ok(StepEnd::Stopped);
                }
            }
        }
    };
    // Something the step left running may hold its output open, so this doesn't wait long.
    while let Ok(Some(line)) = tokio::time::timeout(Duration::from_millis(500), lines.recv()).await
    {
        on_line(line);
    }
    let status = status.map_err(|error| error.to_string())?;
    Ok(if status.success() {
        StepEnd::Done
    } else {
        StepEnd::Failed(status.code())
    })
}

async fn end(child: &mut tokio::process::Child) {
    #[cfg(unix)]
    if let Some(id) = child.id().and_then(|id| i32::try_from(id).ok()) {
        // The step has a process group of its own, so what it started ends with it.
        unsafe {
            libc::killpg(id, libc::SIGTERM);
        }
        if tokio::time::timeout(Duration::from_secs(3), child.wait())
            .await
            .is_ok()
        {
            return;
        }
        unsafe {
            libc::killpg(id, libc::SIGKILL);
        }
    }
    let _ = child.kill().await;
}

fn find_program(
    program: &std::ffi::OsStr,
    env: &[(String, String)],
    root: &Path,
) -> Result<PathBuf, String> {
    let path = env
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("PATH"))
        .map(|(_, value)| value.as_str());
    which::which_in(program, path, root).map_err(|_| {
        format!(
            "{} isn\u{2019}t installed on this computer. Install it, then run the setup again.",
            program.to_string_lossy()
        )
    })
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
