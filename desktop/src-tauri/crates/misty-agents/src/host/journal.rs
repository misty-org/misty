use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use misty_core::protocol::{ProcessExit, RunInfo, RunNote, RunState, Stream};
use serde::{Deserialize, Serialize};

pub(crate) const STREAM_CAP: u64 = 256 * 1024 * 1024;
const SYNC_BYTES: u64 = 64 * 1024;
const SYNC_EVERY: Duration = Duration::from_secs(1);
const KEEP_AFTER_FORGET_MS: u64 = 24 * 60 * 60 * 1000;
const KEEP_AFTER_EXIT_MS: u64 = 14 * 24 * 60 * 60 * 1000;
const SWEEP_EVERY: Duration = Duration::from_secs(60 * 60);
const META: &str = "meta.json";
const MOST_REQUEST: usize = 4 * 1024 * 1024;
const MOST_INVOCATION: usize = 256;
const MOST_INVOCATIONS: usize = 64;
const OUTPUTS: &str = "outputs.ndjson";
pub(crate) const OUTPUTS_CAP: u64 = 64 * 1024 * 1024;
const MOST_MCP_TOKENS: usize = 16;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct StreamMeta {
    pub base: u64,
    pub truncated_before: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct ProcRecord {
    pub key: String,
    pub index: u32,
    pub pid: u32,
    pub pgid: Option<u32>,
    pub start_token: Option<u64>,
    pub program: String,
    pub exit: Option<ProcessExit>,
    pub lost: bool,
    pub streams: [StreamMeta; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Meta {
    pub run_id: String,
    pub account: String,
    pub engine: Option<String>,
    pub agent: Option<String>,
    pub title: Option<String>,
    pub session_id: Option<String>,
    pub request: Option<String>,
    pub state: RunState,
    pub waiting: bool,
    pub resumed: bool,
    pub started_at_ms: u64,
    pub exited_at_ms: Option<u64>,
    pub forgotten_at_ms: Option<u64>,
    pub processes: Vec<ProcRecord>,
    #[serde(default)]
    pub invocations: Vec<String>,
    #[serde(default)]
    pub mcp_tokens: Vec<String>,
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
            agent: None,
            title: None,
            session_id: None,
            request: None,
            state: RunState::Running,
            waiting: false,
            resumed: false,
            started_at_ms: now_ms(),
            exited_at_ms: None,
            forgotten_at_ms: None,
            processes: Vec::new(),
            invocations: Vec::new(),
            mcp_tokens: Vec::new(),
            request_id: None,
            needs_review: false,
            conversation: None,
            folder: None,
        }
    }

    pub(crate) fn runs(&self, invocation: &str) -> bool {
        self.run_id == invocation || self.invocations.iter().any(|id| id == invocation)
    }

    pub(crate) fn info(&self) -> RunInfo {
        let exit = self.processes.iter().rev().find_map(|process| process.exit);
        RunInfo {
            run_id: self.run_id.clone(),
            state: self.state,
            engine: self.engine.clone(),
            agent: self.agent.clone(),
            session_id: self.session_id.clone(),
            request: self.request.clone(),
            processes: self
                .processes
                .iter()
                .map(|process| process.key.clone())
                .collect(),
            exit,
            resumed: self.resumed,
            started_at_ms: self.started_at_ms,
            request_id: self.request_id.clone(),
            needs_review: self.needs_review,
        }
    }

    fn live(&self) -> bool {
        matches!(self.state, RunState::Running | RunState::Waiting)
    }
}

struct Segment {
    file: Option<File>,
    len: u64,
    unsynced: u64,
    synced_at: Instant,
}

pub(crate) struct RunJournal {
    dir: PathBuf,
    cap: u64,
    meta: Mutex<Meta>,
    segments: Mutex<HashMap<(u32, usize), Segment>>,
    stdin: Mutex<Option<File>>,
    outputs: Mutex<Option<(File, u64)>>,
    grew: tokio::sync::Notify,
}

fn stream_index(stream: Stream) -> usize {
    match stream {
        Stream::Stdout => 0,
        Stream::Stderr => 1,
    }
}

fn stream_name(stream: usize) -> &'static str {
    if stream == 0 {
        "stdout"
    } else {
        "stderr"
    }
}

fn private_file(path: &Path, append: bool) -> std::io::Result<File> {
    let mut options = File::options();
    options.create(true).read(true);
    if append {
        options.append(true);
    } else {
        options.write(true);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

impl RunJournal {
    fn segment_path(&self, index: u32, stream: usize, old: bool) -> PathBuf {
        let suffix = if old { ".1" } else { "" };
        self.dir
            .join(format!("p{index}.{}{suffix}.log", stream_name(stream)))
    }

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
            index,
            pid,
            pgid: process_group.then_some(pid),
            start_token: crate::host::terminal::platform::process_start_token(pid),
            program: program.to_owned(),
            exit: None,
            lost: false,
            streams: [StreamMeta::default(), StreamMeta::default()],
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
        for stream in 0..2 {
            if let Some(segment) = lock(&self.segments).get_mut(&(index, stream)) {
                if let Some(file) = &segment.file {
                    let _ = file.sync_data();
                }
                segment.file = None;
            }
        }
        self.grew.notify_waiters();
        self.meta()
    }

    pub(crate) fn write(&self, index: u32, stream: Stream, bytes: &[u8]) {
        let stream = stream_index(stream);
        let mut segments = lock(&self.segments);
        let segment = match segments.entry((index, stream)) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let path = self.segment_path(index, stream, false);
                let file = private_file(&path, true).ok();
                let len = file
                    .as_ref()
                    .and_then(|file| file.metadata().ok())
                    .map_or(0, |metadata| metadata.len());
                entry.insert(Segment {
                    file,
                    len,
                    unsynced: 0,
                    synced_at: Instant::now(),
                })
            }
        };
        if segment.len + bytes.len() as u64 > self.cap / 2 && segment.len > 0 {
            self.rotate(index, stream, segment);
        }
        let Some(file) = segment.file.as_mut() else {
            return;
        };
        if let Err(error) = file.write_all(bytes) {
            tracing::warn!(%error, "couldn't write a run's output to its journal");
            segment.file = None;
            return;
        }
        segment.len += bytes.len() as u64;
        segment.unsynced += bytes.len() as u64;
        if segment.unsynced >= SYNC_BYTES || segment.synced_at.elapsed() >= SYNC_EVERY {
            let _ = file.sync_data();
            segment.unsynced = 0;
            segment.synced_at = Instant::now();
        }
        drop(segments);
        self.grew.notify_waiters();
    }

    fn rotate(&self, index: u32, stream: usize, segment: &mut Segment) {
        if let Some(file) = segment.file.take() {
            let _ = file.sync_data();
        }
        let current = self.segment_path(index, stream, false);
        let old = self.segment_path(index, stream, true);
        let _ = std::fs::rename(&current, &old);
        {
            let mut meta = lock(&self.meta);
            if let Some(process) = meta.processes.get_mut(index as usize) {
                let kept = &mut process.streams[stream];
                kept.truncated_before = kept.base;
                kept.base += segment.len;
            }
            self.save(&meta);
        }
        segment.file = private_file(&current, true).ok();
        segment.len = 0;
        segment.unsynced = 0;
    }

    pub(crate) fn length(&self, index: u32, stream: Stream) -> u64 {
        let stream = stream_index(stream);
        let base = lock(&self.meta)
            .processes
            .get(index as usize)
            .map_or(0, |process| process.streams[stream].base);
        let current = lock(&self.segments)
            .get(&(index, stream))
            .map(|segment| segment.len)
            .or_else(|| {
                std::fs::metadata(self.segment_path(index, stream, false))
                    .ok()
                    .map(|metadata| metadata.len())
            })
            .unwrap_or(0);
        base + current
    }

    pub(crate) fn read(&self, index: u32, stream: Stream, from: u64) -> Option<Vec<u8>> {
        self.read_most(index, stream, from, u64::MAX)
    }

    pub(crate) fn read_most(
        &self,
        index: u32,
        stream: Stream,
        from: u64,
        most: u64,
    ) -> Option<Vec<u8>> {
        let stream_at = stream_index(stream);
        let kept = lock(&self.meta)
            .processes
            .get(index as usize)
            .map(|process| process.streams[stream_at].clone())?;
        if from < kept.truncated_before {
            return None;
        }
        let end = self.length(index, stream).min(from.saturating_add(most));
        if from >= end {
            return Some(Vec::new());
        }
        let mut out = Vec::new();
        if from < kept.base {
            let mut old = File::open(self.segment_path(index, stream_at, true)).ok()?;
            old.seek(SeekFrom::Start(from - kept.truncated_before))
                .ok()?;
            old.take(kept.base.min(end) - from)
                .read_to_end(&mut out)
                .ok()?;
        }
        if end > kept.base {
            let at = from.max(kept.base) - kept.base;
            if let Ok(mut current) = File::open(self.segment_path(index, stream_at, false)) {
                current.seek(SeekFrom::Start(at)).ok()?;
                current
                    .take(end - kept.base - at)
                    .read_to_end(&mut out)
                    .ok()?;
            }
        }
        Some(out)
    }

    /// Thousands of runs are remembered, so one that is over keeps no file open. What still comes opens it once more.
    fn close_files(&self) {
        lock(&self.stdin).take();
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
            *outputs = private_file(&path, true).ok().map(|file| (file, len));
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

    pub(crate) fn note_stdin(&self, bytes: &[u8]) {
        let mut stdin = lock(&self.stdin);
        if stdin.is_none() {
            *stdin = private_file(&self.dir.join("stdin.log"), true).ok();
        }
        if let Some(file) = stdin.as_mut() {
            let mut frame = Vec::with_capacity(bytes.len() + 12);
            frame.extend_from_slice(&now_ms().to_le_bytes());
            frame.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            frame.extend_from_slice(bytes);
            let _ = file.write_all(&frame);
        }
        if self.is_over() {
            stdin.take();
        }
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
            RunNote::Engine(engine) => meta.engine = Some(engine),
            RunNote::Title(title) => meta.title = Some(title),
            RunNote::Agent(agent) => meta.agent = Some(agent),
            RunNote::Request(request) => {
                if request.len() <= MOST_REQUEST {
                    meta.request = Some(request);
                }
            }
            RunNote::McpToken(token) => {
                let token = token.trim().to_owned();
                if !token.is_empty() && token.len() <= 256 && !meta.mcp_tokens.contains(&token) {
                    if meta.mcp_tokens.len() >= MOST_MCP_TOKENS {
                        meta.mcp_tokens.remove(0);
                    }
                    meta.mcp_tokens.push(token);
                }
            }
            RunNote::Invocation(id) => {
                meta.forgotten_at_ms = None;
                if !id.is_empty() && id.len() <= MOST_INVOCATION && !meta.runs(&id) {
                    if meta.invocations.len() >= MOST_INVOCATIONS {
                        meta.invocations.remove(0);
                    }
                    meta.invocations.push(id);
                }
            }
            RunNote::Handled => meta.resumed = true,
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
            RunNote::State(state) => {
                if state == RunState::Resumed {
                    meta.resumed = true;
                }
                meta.state = state;
                meta.waiting = state == RunState::Waiting;
                if !meta.live() && meta.exited_at_ms.is_none() {
                    meta.exited_at_ms = Some(now_ms());
                }
            }
        })
    }
}

pub(crate) struct Journal {
    dir: PathBuf,
    cap: u64,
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
        Self::with_cap(dir, STREAM_CAP)
    }

    pub(crate) fn with_cap(dir: PathBuf, cap: u64) -> Self {
        Self {
            dir,
            cap,
            runs: Mutex::new(HashMap::new()),
            swept_at: Mutex::new(Instant::now()),
        }
    }

    #[cfg(test)]
    pub(crate) fn load(&self) -> std::io::Result<Loaded> {
        self.load_keeping(&std::collections::HashSet::new())
    }

    pub(crate) fn load_keeping(
        &self,
        kept: &std::collections::HashSet<String>,
    ) -> std::io::Result<Loaded> {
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
            let Some(mut meta) = crate::host::terminal::persist::io::load_json::<Meta>(&dir.join(META))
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
                for process in meta
                    .processes
                    .iter_mut()
                    .filter(|p| p.exit.is_none() && !kept.contains(&p.key))
                {
                    let same = process.start_token.is_some()
                        && crate::host::terminal::platform::process_start_token(process.pid)
                            == process.start_token;
                    if same {
                        end_orphan(process);
                    }
                    process.lost = true;
                    lost = true;
                }
                let carried = meta.processes.iter().any(|p| kept.contains(&p.key));
                if (lost || meta.processes.is_empty()) && !carried {
                    meta.state = RunState::Interrupted;
                    meta.waiting = false;
                    meta.needs_review = true;
                    meta.exited_at_ms = Some(now);
                    loaded.interrupted.push(meta.run_id.clone());
                }
            }
            let journal = Arc::new(RunJournal {
                dir: dir.clone(),
                cap: self.cap,
                meta: Mutex::new(meta),
                segments: Mutex::new(HashMap::new()),
                stdin: Mutex::new(None),
                outputs: Mutex::new(None),
                grew: tokio::sync::Notify::new(),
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
            cap: self.cap,
            meta: Mutex::new(Meta::new(run_id, account)),
            segments: Mutex::new(HashMap::new()),
            stdin: Mutex::new(None),
            outputs: Mutex::new(None),
            grew: tokio::sync::Notify::new(),
        });
        journal.save(&journal.meta());
        runs.insert(run_id.to_owned(), journal.clone());
        Some(journal)
    }

    pub(crate) fn mcp_tokens(&self) -> Vec<(String, String)> {
        lock(&self.runs)
            .values()
            .map(|journal| journal.meta())
            .filter(Meta::live)
            .flat_map(|meta| {
                let run = meta.run_id.clone();
                meta.mcp_tokens
                    .into_iter()
                    .map(move |token| (token, run.clone()))
            })
            .collect()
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

    pub(crate) fn list(&self) -> Vec<RunInfo> {
        let mut runs: Vec<RunInfo> = lock(&self.runs)
            .values()
            .map(|journal| journal.meta())
            .filter(|meta| meta.forgotten_at_ms.is_none())
            .map(|meta| meta.info())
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
        self.dir.with_file_name(misty_core::project::run_snapshots::STORE)
    }

    pub(crate) fn counts(&self) -> (u32, u32) {
        let mut running = 0;
        let mut waiting = 0;
        for journal in lock(&self.runs).values() {
            let meta = journal.meta();
            if meta.forgotten_at_ms.is_some() {
                continue;
            }
            match meta.state {
                RunState::Running => running += 1,
                RunState::Waiting => waiting += 1,
                RunState::Exited | RunState::Interrupted | RunState::Resumed => {}
            }
        }
        (running, waiting)
    }

    pub(crate) fn forget(&self, run_id: &str) {
        if let Some(journal) = self.get(run_id) {
            journal.update(|meta| {
                meta.forgotten_at_ms.get_or_insert(now_ms());
            });
        }
        self.sweep(now_ms());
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
    if let Some(at) = meta.forgotten_at_ms {
        if now.saturating_sub(at) >= KEEP_AFTER_FORGET_MS {
            return true;
        }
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
