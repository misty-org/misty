use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

pub(crate) use misty_core::clock::now_ms_u64 as now_ms;
use misty_core::protocol::{ProcessExit, RunState};
use serde::{Deserialize, Serialize};

const KEEP_AFTER_EXIT_MS: u64 = 14 * 24 * 60 * 60 * 1000;
const SWEEP_EVERY: Duration = Duration::from_secs(60 * 60);
const META: &str = "meta.json";
const MOST_INVOCATION: usize = 256;
const MOST_INVOCATIONS: usize = 64;
const OUTPUTS: &str = "outputs.ndjson";
pub(crate) const OUTPUTS_CAP: u64 = 64 * 1024 * 1024;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What changed about a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RunNote {
    /// The agent's own ID of the conversation.
    SessionId(String),
    /// Whether it waits for an answer.
    Waiting(bool),
    /// One more message for the session this run opened.
    Invocation(String),
    Over,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct ProcRecord {
    pub key: String,
    pub pid: u32,
    pub pgid: Option<u32>,
    pub start_token: Option<u64>,
    pub program: String,
    pub exit: Option<ProcessExit>,
    pub lost: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Meta {
    pub run_id: String,
    pub account: String,
    pub engine: Option<String>,
    pub session_id: Option<String>,
    pub state: RunState,
    pub waiting: bool,
    pub started_at_ms: u64,
    pub exited_at_ms: Option<u64>,
    pub processes: Vec<ProcRecord>,
    #[serde(default)]
    pub invocations: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(default)]
    pub needs_review: bool,
    /// The conversation an agent's session belongs to, and the folder it works in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
}

impl Meta {
    pub(crate) fn new(run_id: &str, account: &str) -> Self {
        Self {
            run_id: run_id.to_owned(),
            account: account.to_owned(),
            engine: None,
            session_id: None,
            state: RunState::Running,
            waiting: false,
            started_at_ms: now_ms(),
            exited_at_ms: None,
            processes: Vec::new(),
            invocations: Vec::new(),
            request_id: None,
            needs_review: false,
            conversation: None,
            folder: None,
        }
    }

    pub(crate) fn runs(&self, invocation: &str) -> bool {
        self.run_id == invocation || self.invocations.iter().any(|id| id == invocation)
    }

    fn live(&self) -> bool {
        matches!(self.state, RunState::Running | RunState::Waiting)
    }
}

pub(crate) struct RunJournal {
    dir: PathBuf,
    meta: Mutex<Meta>,
    outputs: Mutex<Option<(File, u64)>>,
}

fn private_file(path: &Path) -> std::io::Result<File> {
    let mut options = File::options();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

impl RunJournal {
    pub(crate) fn meta(&self) -> Meta {
        lock(&self.meta).clone()
    }

    pub(crate) fn run_id(&self) -> String {
        lock(&self.meta).run_id.clone()
    }

    fn save(&self, meta: &Meta) {
        if let Err(error) =
            crate::host::terminal::persist::io::save_json_to_path(&self.dir.join(META), meta)
        {
            tracing::warn!(%error, run = %meta.run_id, "couldn't save a run's journal");
        }
    }

    pub(crate) fn set_request_id(&self, request_id: String) -> Meta {
        self.update(|meta| {
            if !request_id.is_empty() {
                meta.request_id = Some(request_id);
            }
        })
    }

    pub(crate) fn update(&self, change: impl FnOnce(&mut Meta)) -> Meta {
        let mut meta = lock(&self.meta);
        change(&mut meta);
        self.save(&meta);
        meta.clone()
    }

    pub(crate) fn process_started(
        &self,
        key: &str,
        pid: u32,
        process_group: bool,
        program: &str,
    ) -> u32 {
        let mut meta = lock(&self.meta);
        let index = meta.processes.len() as u32;
        meta.processes.push(ProcRecord {
            key: key.to_owned(),
            pid,
            pgid: process_group.then_some(pid),
            start_token: crate::host::terminal::platform::process_start_token(pid),
            program: program.to_owned(),
            exit: None,
            lost: false,
        });
        if !meta.live() {
            meta.state = if meta.waiting {
                RunState::Waiting
            } else {
                RunState::Running
            };
            meta.exited_at_ms = None;
        }
        self.save(&meta);
        index
    }

    pub(crate) fn process_exited(&self, index: u32, exit: ProcessExit) -> Meta {
        let mut meta = lock(&self.meta);
        if let Some(process) = meta.processes.get_mut(index as usize) {
            process.exit = Some(exit);
        }
        if meta.live() && meta.processes.iter().all(|process| process.exit.is_some()) {
            meta.state = RunState::Exited;
            meta.waiting = false;
            meta.exited_at_ms = Some(now_ms());
        }
        self.save(&meta);
        let over = !meta.live();
        drop(meta);
        if over {
            self.close_files();
        }
        self.meta()
    }

    /// Thousands of runs are remembered, so one that is over keeps no file open. What still comes opens it once more.
    fn close_files(&self) {
        lock(&self.outputs).take();
    }

    fn is_over(&self) -> bool {
        !lock(&self.meta).live()
    }

    pub(crate) fn append_output(&self, seq: u64, output: &str, droppable: bool) {
        let mut outputs = lock(&self.outputs);
        if outputs.is_none() {
            let path = self.dir.join(OUTPUTS);
            let len = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
            *outputs = private_file(&path).ok().map(|file| (file, len));
        }
        let Some((file, len)) = outputs.as_mut() else {
            return;
        };
        let line = format!("{seq}\t{output}\n");
        if !(droppable && *len >= OUTPUTS_CAP) && file.write_all(line.as_bytes()).is_ok() {
            *len += line.len() as u64;
        }
        if self.is_over() {
            outputs.take();
        }
    }

    pub(crate) fn outputs_since(&self, since: u64) -> Vec<(u64, String)> {
        let _held = lock(&self.outputs);
        let Ok(text) = std::fs::read_to_string(self.dir.join(OUTPUTS)) else {
            return Vec::new();
        };
        text.lines()
            .filter_map(|line| {
                let (seq, output) = line.split_once('\t')?;
                let seq = seq.parse::<u64>().ok()?;
                (seq > since).then(|| (seq, output.to_owned()))
            })
            .collect()
    }

    pub(crate) fn note(&self, note: RunNote) -> Meta {
        let meta = self.write_note(note);
        if !meta.live() {
            self.close_files();
        }
        meta
    }

    fn write_note(&self, note: RunNote) -> Meta {
        self.update(|meta| match note {
            RunNote::SessionId(id) => meta.session_id = Some(id),
            RunNote::Invocation(id) => {
                if !id.is_empty() && id.len() <= MOST_INVOCATION && !meta.runs(&id) {
                    if meta.invocations.len() >= MOST_INVOCATIONS {
                        meta.invocations.remove(0);
                    }
                    meta.invocations.push(id);
                }
            }
            RunNote::Waiting(waiting) => {
                meta.waiting = waiting;
                if meta.live() {
                    meta.state = if waiting {
                        RunState::Waiting
                    } else {
                        RunState::Running
                    };
                }
            }
            RunNote::Over => {
                meta.state = RunState::Exited;
                meta.waiting = false;
                meta.exited_at_ms.get_or_insert_with(now_ms);
            }
        })
    }
}

pub(crate) struct Journal {
    dir: PathBuf,
    runs: Mutex<HashMap<String, Arc<RunJournal>>>,
    swept_at: Mutex<Instant>,
}

fn safe_run_id(run_id: &str) -> bool {
    !run_id.is_empty()
        && run_id.len() <= 128
        && run_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
        && !run_id.starts_with('.')
}

fn folder_name(run_id: &str) -> String {
    run_id.replace(':', "_")
}

fn private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(path)
}

pub(crate) struct Loaded {
    pub interrupted: Vec<String>,
    pub swept: usize,
}

/// The conversation in a session's name. A window's name for one also says the agent, the account and the run.
pub(crate) fn conversation_of(session: &str) -> &str {
    session.split('\n').nth(2).unwrap_or(session)
}

impl Journal {
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            runs: Mutex::new(HashMap::new()),
            swept_at: Mutex::new(Instant::now()),
        }
    }

    pub(crate) fn load(&self) -> std::io::Result<Loaded> {
        private_dir(&self.dir)?;
        let mut loaded = Loaded {
            interrupted: Vec::new(),
            swept: 0,
        };
        let now = now_ms();
        for entry in std::fs::read_dir(&self.dir)?.flatten() {
            let dir = entry.path();
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let Some(mut meta) =
                crate::host::terminal::persist::io::load_json::<Meta>(&dir.join(META))
            else {
                let _ = std::fs::remove_dir_all(&dir);
                loaded.swept += 1;
                continue;
            };
            if expired(&meta, now) {
                let _ = std::fs::remove_dir_all(&dir);
                loaded.swept += 1;
                continue;
            }
            if meta.live() {
                let mut lost = false;
                for process in meta.processes.iter_mut().filter(|p| p.exit.is_none()) {
                    let same = process.start_token.is_some()
                        && crate::host::terminal::platform::process_start_token(process.pid)
                            == process.start_token;
                    if same {
                        end_orphan(process);
                    }
                    process.lost = true;
                    lost = true;
                }
                if lost || meta.processes.is_empty() {
                    meta.state = RunState::Interrupted;
                    meta.waiting = false;
                    meta.needs_review = true;
                    meta.exited_at_ms = Some(now);
                    loaded.interrupted.push(meta.run_id.clone());
                }
            }
            let journal = Arc::new(RunJournal {
                dir: dir.clone(),
                meta: Mutex::new(meta),
                outputs: Mutex::new(None),
            });
            journal.save(&journal.meta());
            lock(&self.runs).insert(journal.run_id(), journal);
        }
        Ok(loaded)
    }

    pub(crate) fn open(&self, run_id: &str, account: &str) -> Option<Arc<RunJournal>> {
        if !safe_run_id(run_id) {
            return None;
        }
        // This program can go on for weeks, so old runs also go while it does.
        let sweeps = {
            let mut swept_at = lock(&self.swept_at);
            let due = swept_at.elapsed() >= SWEEP_EVERY;
            if due {
                *swept_at = Instant::now();
            }
            due
        };
        if sweeps {
            self.sweep(now_ms());
        }
        let mut runs = lock(&self.runs);
        if let Some(journal) = runs.get(run_id) {
            return Some(journal.clone());
        }
        let dir = self.dir.join(folder_name(run_id));
        if let Err(error) = private_dir(&dir) {
            tracing::warn!(%error, run = run_id, "couldn't make a run's journal");
            return None;
        }
        let journal = Arc::new(RunJournal {
            dir,
            meta: Mutex::new(Meta::new(run_id, account)),
            outputs: Mutex::new(None),
        });
        journal.save(&journal.meta());
        runs.insert(run_id.to_owned(), journal.clone());
        Some(journal)
    }

    pub(crate) fn get(&self, run_id: &str) -> Option<Arc<RunJournal>> {
        lock(&self.runs).get(run_id).cloned()
    }

    /// The journal that holds a run. A session keeps one for all of its runs.
    pub(crate) fn holding(&self, run_id: &str) -> Option<Arc<RunJournal>> {
        let runs = lock(&self.runs);
        let holds = |journal: &&Arc<RunJournal>| lock(&journal.meta).runs(run_id);
        runs.get(run_id)
            .or_else(|| runs.values().find(holds))
            .cloned()
    }

    /// The last session an agent had for a conversation in a folder.
    pub(crate) fn last_of(&self, conversation: &str, engine: &str, folder: &Path) -> Option<Meta> {
        lock(&self.runs)
            .values()
            .map(|journal| journal.meta())
            .filter(|meta| {
                meta.conversation
                    .as_deref()
                    .is_some_and(|kept| conversation_of(kept) == conversation)
                    && meta.engine.as_deref() == Some(engine)
                    && meta.folder.as_deref() == Some(folder)
                    && meta.session_id.is_some()
            })
            .max_by_key(|meta| meta.started_at_ms)
    }

    /// Every run that is remembered, the oldest first.
    pub(crate) fn list(&self) -> Vec<Meta> {
        let mut runs: Vec<Meta> = lock(&self.runs)
            .values()
            .map(|journal| journal.meta())
            .collect();
        runs.sort_by_key(|run| run.started_at_ms);
        runs
    }

    /// Whether this host ran agents for an account.
    pub(crate) fn knows_account(&self, account: &str) -> bool {
        lock(&self.runs)
            .values()
            .any(|journal| journal.meta().account == account)
    }

    /// Where the host keeps what a folder held before the runs it starts itself.
    pub(crate) fn snapshots(&self) -> PathBuf {
        self.dir
            .with_file_name(misty_core::project::run_snapshots::STORE)
    }

    pub(crate) fn counts(&self) -> (u32, u32) {
        let mut running = 0;
        let mut waiting = 0;
        for journal in lock(&self.runs).values() {
            let state = lock(&journal.meta).state;
            match state {
                RunState::Running => running += 1,
                RunState::Waiting => waiting += 1,
                RunState::Exited | RunState::Interrupted => {}
            }
        }
        (running, waiting)
    }

    pub(crate) fn sweep(&self, now: u64) -> usize {
        let mut runs = lock(&self.runs);
        let gone: Vec<String> = runs
            .iter()
            .filter(|(_, journal)| expired(&journal.meta(), now))
            .map(|(id, _)| id.clone())
            .collect();
        for id in &gone {
            if let Some(journal) = runs.remove(id) {
                let _ = std::fs::remove_dir_all(&journal.dir);
            }
        }
        gone.len()
    }
}

fn expired(meta: &Meta, now: u64) -> bool {
    if meta.live() {
        return false;
    }
    let ended = meta.exited_at_ms.unwrap_or(meta.started_at_ms);
    now.saturating_sub(ended) >= KEEP_AFTER_EXIT_MS
}

fn end_orphan(process: &ProcRecord) {
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(process.pid) {
        // SAFETY: the process was started by an earlier host and matched by its start time; only it and its own group are signalled.
        unsafe {
            if let Some(group) = process.pgid.and_then(|group| i32::try_from(group).ok()) {
                libc::kill(-group, libc::SIGKILL);
            }
            libc::kill(pid, libc::SIGKILL);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &process.pid.to_string(), "/T", "/F"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
}

#[cfg(test)]
#[path = "journal_tests.rs"]
mod tests;
