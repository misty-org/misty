use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use protocol::{HostEvent, RemoteAuditEntry, Reply};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::clients::Clients;
use crate::engines::Engines;
use crate::realtime::Realtime;
use crate::runs::Runs;
use crate::settings::Settings;
use crate::terminals::{OpenRequest as TerminalOpenRequest, Terminals};

#[path = "paired_stream.rs"]
mod paired_stream;
#[path = "paired_terminal.rs"]
mod paired_terminal;

const TRUSTED_FILE: &str = "trusted_devices.json";
const AUDIT_FILE: &str = "remote_control_audit.jsonl";
const AUDIT_KEEP_MS: u64 = 90 * 24 * 60 * 60 * 1000;
const MAX_SEEN_JTIS: usize = 512;
const MAX_READ_BYTES: usize = 256 * 1024;
const MAX_LIST_ENTRIES: usize = 500;
const MAX_DIFF_BYTES: usize = 128 * 1024;
const VIRTUAL_CLIENT_BASE: u64 = 1 << 62;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            if cfg!(target_os = "macos") {
                "Mac".to_owned()
            } else {
                "Windows PC".to_owned()
            }
        })
}

fn host_platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else {
        "windows"
    }
}

fn random_id(prefix: &str) -> String {
    let mut bytes = [0_u8; 16];
    let _ = getrandom::fill(&mut bytes);
    let mut out = String::with_capacity(prefix.len() + 32);
    out.push_str(prefix);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

#[derive(Deserialize)]
struct IncomingRequest {
    request_id: String,
    from_device_id: String,
    #[serde(default)]
    from_jkt: String,
    op: String,
    #[serde(default)]
    args: Value,
    #[serde(default)]
    proof: String,
    #[serde(default)]
    two_factor_verified: bool,
}

fn requires_two_factor(op: &str) -> bool {
    matches!(
        op,
        "terminal.list"
            | "terminal.open"
            | "terminal.attach"
            | "terminal.input"
            | "terminal.resize"
            | "terminal.close"
            | "folder.list"
            | "folder.read"
            | "turn.steer"
    )
}

#[derive(Default, Serialize, Deserialize)]
struct TrustedDevices {
    keys: HashMap<String, String>,
}

enum StreamKind {
    Terminal { terminal_id: String },
    HostEvents,
}

struct ActiveStream {
    virtual_client: u64,
    kind: StreamKind,
}

enum DispatchOutcome {
    Now(Value),
    Stream {
        result: Value,
        stream_id: String,
        flush: Box<dyn FnOnce() + Send>,
    },
    Async,
}

fn terminal_payload(event: HostEvent) -> Option<(Value, bool)> {
    Some(match event {
        HostEvent::TerminalSnapshot { id, seq, ansi } => (
            json!({
                "event": "snapshot",
                "id": id,
                "terminal_seq": seq,
                "data": base64::engine::general_purpose::STANDARD.encode(ansi),
            }),
            false,
        ),
        HostEvent::TerminalOutput { id, seq, bytes } => (
            json!({
                "event": "output",
                "id": id,
                "terminal_seq": seq,
                "data": base64::engine::general_purpose::STANDARD.encode(bytes),
            }),
            false,
        ),
        HostEvent::TerminalState {
            id,
            agent,
            state,
            title,
            cwd,
            custom_label,
            resume_command,
        } => (
            json!({
                "event": "state",
                "id": id,
                "agent": agent,
                "state": format!("{state:?}").to_lowercase(),
                "title": title,
                "custom_label": custom_label,
                "resume_command": resume_command,
                "cwd": cwd.map(|p| p.to_string_lossy().into_owned()),
            }),
            false,
        ),
        HostEvent::TerminalClosed { id, code } => (
            json!({
                "event": "closed",
                "id": id,
                "code": code,
            }),
            true,
        ),
        _ => return None,
    })
}

struct BufferedStreamState {
    ready: bool,
    closed: bool,
    buffered: Vec<Value>,
}

pub(crate) struct RemoteControl {
    device_id: Mutex<Option<String>>,
    trusted_path: PathBuf,
    audit_path: PathBuf,
    settings: Arc<Settings>,
    clients: Arc<Clients>,
    runs: Arc<Runs>,
    terminals: Arc<Terminals>,
    engines: Arc<Engines>,
    realtime: Arc<Realtime>,
    runtime: tokio::runtime::Handle,
    trusted: Mutex<HashMap<String, String>>,
    seen_jtis: Mutex<VecDeque<(String, u64)>>,
    streams: Mutex<HashMap<String, ActiveStream>>,
    paired_budget: Mutex<paired_stream::Budget>,
    next_virtual_client: AtomicU64,
    audit_lock: Mutex<()>,
}

impl RemoteControl {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        dir: &Path,
        settings: Arc<Settings>,
        clients: Arc<Clients>,
        runs: Arc<Runs>,
        terminals: Arc<Terminals>,
        engines: Arc<Engines>,
        realtime: Arc<Realtime>,
        runtime: tokio::runtime::Handle,
    ) -> Arc<Self> {
        let trusted_path = dir.join(TRUSTED_FILE);
        let audit_path = dir.join(AUDIT_FILE);
        let stored: TrustedDevices =
            crate::herdr::persist::io::load_json(&trusted_path).unwrap_or_default();
        let control = Arc::new(Self {
            device_id: Mutex::new(None),
            trusted_path,
            audit_path,
            settings,
            clients,
            runs,
            terminals,
            engines,
            realtime,
            runtime,
            trusted: Mutex::new(stored.keys),
            seen_jtis: Mutex::new(VecDeque::new()),
            streams: Mutex::new(HashMap::new()),
            paired_budget: Mutex::default(),
            next_virtual_client: AtomicU64::new(VIRTUAL_CLIENT_BASE),
            audit_lock: Mutex::new(()),
        });
        control.prune_audit();
        control
    }

    pub(crate) fn set_device_id(&self, device_id: Option<String>) {
        *lock(&self.device_id) = device_id;
    }

    pub(crate) fn send_hello(&self) {
        let frame = json!({
            "type": "host.hello",
            "name": computer_name(),
            "platform": host_platform(),
            "remote_control": self.settings.kept().remote_control,
        });
        self.realtime.send_raw(frame.to_string());
    }

    pub(crate) fn trust(&self, device_id: String, jkt: String) -> std::io::Result<()> {
        let mut trusted = lock(&self.trusted);
        trusted.insert(device_id, jkt);
        let stored = TrustedDevices {
            keys: trusted.clone(),
        };
        crate::herdr::persist::io::save_json_to_path(&self.trusted_path, &stored)
    }

    pub(crate) fn audit(&self, limit: usize) -> Vec<RemoteAuditEntry> {
        let _guard = lock(&self.audit_lock);
        let Ok(raw) = std::fs::read_to_string(&self.audit_path) else {
            return Vec::new();
        };
        let mut entries: Vec<RemoteAuditEntry> = raw
            .lines()
            .filter_map(|line| serde_json::from_str::<RemoteAuditEntry>(line).ok())
            .collect();
        entries.reverse();
        if limit > 0 && entries.len() > limit {
            entries.truncate(limit);
        }
        entries
    }

    pub(crate) fn close_stream(&self, stream_id: &str) {
        let removed = lock(&self.streams).remove(stream_id);
        let Some(active) = removed else {
            return;
        };
        match active.kind {
            StreamKind::Terminal { terminal_id } => {
                self.terminals.detach(active.virtual_client, &terminal_id);
                self.clients.remove_sink(active.virtual_client);
            }
            StreamKind::HostEvents => {
                self.clients.remove_broadcast_sink(active.virtual_client);
            }
        }
    }

    pub(crate) fn close_all_streams(&self) {
        let ids: Vec<String> = lock(&self.streams).keys().cloned().collect();
        for id in ids {
            self.close_stream(&id);
        }
    }

    pub(crate) fn handle_frame(self: &Arc<Self>, frame: &Value) {
        match frame["type"].as_str() {
            Some("host.stream_close") => {
                if let Some(stream_id) = frame["stream_id"].as_str() {
                    self.close_stream(stream_id);
                }
                return;
            }
            Some("host.request") => {}
            _ => return,
        }
        let Ok(request) = serde_json::from_value::<IncomingRequest>(frame.clone()) else {
            return;
        };
        if !self.settings.kept().remote_control {
            self.reply_error(
                &request.request_id,
                "remote_control_off",
                "Remote control is off on this device.",
            );
            return;
        }
        let subject = subject_of(&request.op, &request.args);
        let target_device = lock(&self.device_id).clone().unwrap_or_default();
        let args_bytes = compact_args(&request.args);
        let proof_req = session::HostRequest {
            request_id: &request.request_id,
            target_device_id: &target_device,
            op: &request.op,
            args: &args_bytes,
            issued_at: now_secs(),
        };
        let verified = match session::verify_host_proof(
            &request.proof,
            &proof_req,
            &request.from_jkt,
            now_secs(),
        ) {
            Ok(verified) => verified,
            Err(_) => {
                self.record_audit(
                    &request.from_device_id,
                    &request.op,
                    &subject,
                    "refused",
                    "invalid_proof",
                );
                self.reply_error(
                    &request.request_id,
                    "invalid_proof",
                    "The request's proof is not valid.",
                );
                return;
            }
        };
        if !self.remember_jti(&verified.jti) {
            self.record_audit(
                &request.from_device_id,
                &request.op,
                &subject,
                "refused",
                "replay",
            );
            self.reply_error(
                &request.request_id,
                "invalid_proof",
                "That request was already seen.",
            );
            return;
        }
        if !self.check_tofu(&request.from_device_id, &verified.jkt) {
            self.record_audit(
                &request.from_device_id,
                &request.op,
                &subject,
                "refused",
                "device_key_changed",
            );
            self.reply_error(
                &request.request_id,
                "device_key_changed",
                "That device's key changed; confirm it on this device first.",
            );
            return;
        }
        if requires_two_factor(&request.op)
            && !request.two_factor_verified
            && !request.from_device_id.eq_ignore_ascii_case(&target_device)
        {
            self.record_audit(
                &request.from_device_id,
                &request.op,
                &subject,
                "refused",
                "two_factor_required",
            );
            self.reply_error(
                &request.request_id,
                "two_factor_required",
                "Turn on two-factor authentication to use terminals, folders, or steering from another device.",
            );
            return;
        }
        match self.dispatch(&request, &subject) {
            Ok(DispatchOutcome::Now(result)) => {
                self.record_audit(
                    &request.from_device_id,
                    &request.op,
                    &subject,
                    "allowed",
                    "",
                );
                self.reply_ok(&request.request_id, result);
            }
            Ok(DispatchOutcome::Stream {
                result,
                stream_id,
                flush,
            }) => {
                self.record_audit(
                    &request.from_device_id,
                    &request.op,
                    &subject,
                    "allowed",
                    "",
                );
                self.reply_ok_stream(&request.request_id, result, &stream_id);
                flush();
            }
            Ok(DispatchOutcome::Async) => {}
            Err((code, message)) => {
                self.record_audit(
                    &request.from_device_id,
                    &request.op,
                    &subject,
                    "refused",
                    code,
                );
                self.reply_error(&request.request_id, code, &message);
            }
        }
    }

    fn remember_jti(&self, jti: &str) -> bool {
        let now = now_secs();
        let mut seen = lock(&self.seen_jtis);
        while let Some((_, at)) = seen.front() {
            if now.saturating_sub(*at) > session::HOST_PROOF_MAX_AGE_SECS * 2 {
                seen.pop_front();
            } else {
                break;
            }
        }
        if seen.iter().any(|(existing, _)| existing == jti) {
            return false;
        }
        if seen.len() >= MAX_SEEN_JTIS {
            seen.pop_front();
        }
        seen.push_back((jti.to_owned(), now));
        true
    }

    fn check_tofu(&self, device_id: &str, jkt: &str) -> bool {
        let mut trusted = lock(&self.trusted);
        match trusted.get(device_id) {
            Some(pinned) => pinned == jkt,
            None => {
                trusted.insert(device_id.to_owned(), jkt.to_owned());
                let stored = TrustedDevices {
                    keys: trusted.clone(),
                };
                let _ = crate::herdr::persist::io::save_json_to_path(&self.trusted_path, &stored);
                true
            }
        }
    }

    fn authorized_roots(&self) -> Vec<PathBuf> {
        let mut roots = BTreeSet::new();
        for info in self.engines.list() {
            if info.thread.is_some() {
                continue;
            }
            if let Some(folder) = info.folder {
                if let Ok(canon) = std::fs::canonicalize(folder) {
                    roots.insert(canon);
                }
            }
        }
        for term in self.terminals.list() {
            if let Ok(canon) = std::fs::canonicalize(term.folder) {
                roots.insert(canon);
            }
        }
        roots.into_iter().collect()
    }

    fn status_snapshot(&self) -> Value {
        let (running, waiting) = self.runs.live_count();
        let terminals = self.terminals.list();
        let engines = self.engines.list();
        let folders: Vec<String> = self
            .authorized_roots()
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        json!({
            "remote_control": self.settings.kept().remote_control,
            "running": running,
            "waiting": waiting,
            "terminals": terminals.len(),
            "engines": engines.len(),
            "folders": folders,
        })
    }

    fn runs_snapshot(&self) -> Value {
        let runs: Vec<Value> = self
            .runs
            .list()
            .into_iter()
            .filter(|run| run.thread.is_none())
            .map(|run| {
                json!({
                    "run_id": run.run_id,
                    "state": format!("{:?}", run.state).to_lowercase(),
                    "engine": run.engine,
                    "agent": run.agent,
                    "thread": run.thread,
                    "request": run.request,
                    "started_at_ms": run.started_at_ms,
                })
            })
            .collect();
        let engines: Vec<Value> = self
            .engines
            .list()
            .into_iter()
            .filter(|info| info.thread.is_none())
            .map(|info| {
                json!({
                    "session": info.session,
                    "run_id": info.run_id,
                    "engine": info.engine,
                    "folder": info.folder.map(|p| p.to_string_lossy().into_owned()),
                    "open_turn": info.open_turn,
                    "waiting": info.waiting,
                    "request": info.request,
                })
            })
            .collect();
        json!({ "runs": runs, "engines": engines })
    }

    fn terminals_snapshot(&self) -> Vec<Value> {
        self.terminals
            .list()
            .into_iter()
            .map(|item| {
                json!({
                    "id": item.id,
                    "title": item.title,
                    "folder": item.folder.to_string_lossy(),
                    "seq": item.seq,
                    "created": item.created,
                    "running": item.running,
                })
            })
            .collect()
    }

    fn resolve_engine_session(&self, args: &Value) -> Result<String, (&'static str, String)> {
        let session = args
            .get("session")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty());
        let run = args
            .get("run_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty());
        if session.is_none() && run.is_none() {
            return Err(("invalid", "Missing session or run_id.".into()));
        }
        let target = self
            .engines
            .list()
            .into_iter()
            .find(|e| session.is_none_or(|s| s == e.session) && run.is_none_or(|r| r == e.run_id))
            .ok_or((
                "not_found",
                "The engine session is no longer active.".into(),
            ))?;
        if target.thread.is_some() {
            return Err((
                "forbidden",
                "Use the conversation to control this run.".into(),
            ));
        }
        Ok(target.session)
    }

    fn dispatch(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
    ) -> Result<DispatchOutcome, (&'static str, String)> {
        let op = request.op.as_str();
        let args = &request.args;
        let mut viewer = None;
        if op.starts_with("terminal.") {
            if args["scope"] == "personal" && matches!(op, "terminal.list" | "terminal.open") {
                return self.paired_terminal(request);
            }
            if op == "terminal.open" && args["kind"] == "herdr" {
                return Err(("denied", "Herdr requires a paired personal project.".into()));
            }
            if let Some(id) = args["id"]
                .as_str()
                .filter(|id| protocol::private_terminal_id(id))
            {
                viewer = self.check_paired_terminal(request, id)?;
            }
        }
        match op {
            "status.get" => Ok(DispatchOutcome::Now(self.status_snapshot())),
            "runs.list" => Ok(DispatchOutcome::Now(self.runs_snapshot())),
            "host.subscribe" => self.start_host_stream(),
            "terminal.list" => Ok(DispatchOutcome::Now(json!({
                "terminals": self.terminals_snapshot()
            }))),
            "terminal.open" => {
                let folder = match args
                    .get("folder")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    Some(raw) => self.authorized_path(raw)?,
                    None => self.authorized_roots().into_iter().next().ok_or_else(|| {
                        (
                            "denied",
                            "No authorized folder is active on this device.".into(),
                        )
                    })?,
                };
                let id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| random_id("term_"));
                let cols = args
                    .get("cols")
                    .and_then(Value::as_u64)
                    .and_then(|v| u16::try_from(v).ok())
                    .filter(|&v| v >= 2)
                    .unwrap_or(80);
                let rows = args
                    .get("rows")
                    .and_then(Value::as_u64)
                    .and_then(|v| u16::try_from(v).ok())
                    .filter(|&v| v >= 2)
                    .unwrap_or(24);
                let temp_client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
                let info = self
                    .terminals
                    .open(
                        temp_client,
                        TerminalOpenRequest {
                            id: id.clone(),
                            account: None,
                            window: "remote".to_owned(),
                            folder: folder.clone(),
                            lent: vec![(folder, true)],
                            engine_folders: self.authorized_roots(),
                            env: Vec::new(),
                            cols,
                            rows,
                        },
                    )
                    .map_err(|err| ("failed", err.to_string()))?;
                self.terminals.detach(temp_client, &id);
                Ok(DispatchOutcome::Now(json!({
                    "id": info.id,
                    "title": info.title,
                    "folder": info.folder.to_string_lossy(),
                    "seq": info.seq,
                    "created": info.created,
                    "running": info.running,
                })))
            }
            "terminal.attach" => {
                let id = str_arg(args, "id")?;
                let since_seq = args.get("since_seq").and_then(Value::as_u64);
                match viewer {
                    Some(viewer) if args["snapshot_chunks"] == true => {
                        self.start_paired_stream(id, since_seq, viewer)
                    }
                    other => self.start_terminal_stream(id, since_seq, other),
                }
            }
            "terminal.input" => {
                let id = str_arg(args, "id")?;
                let input = str_arg(args, "data")?;
                self.terminals
                    .write(id, input.as_bytes().to_vec())
                    .map_err(|err| ("failed", err.to_string()))?;
                Ok(DispatchOutcome::Now(json!({ "written": input.len() })))
            }
            "terminal.resize" => {
                let id = str_arg(args, "id")?;
                let cols = u16_arg(args, "cols")?;
                let rows = u16_arg(args, "rows")?;
                self.terminals
                    .resize(id, cols, rows)
                    .map_err(|err| ("failed", err.to_string()))?;
                Ok(DispatchOutcome::Now(json!({ "ok": true })))
            }
            "terminal.close" => {
                let id = str_arg(args, "id")?;
                self.terminals.close(id);
                Ok(DispatchOutcome::Now(json!({ "ok": true })))
            }
            "approval.answer" => {
                let session = self.resolve_engine_session(args)?;
                if let (Some(ask), Some(verdict)) = (
                    args.get("ask").and_then(Value::as_u64),
                    args.get("verdict").and_then(Value::as_str),
                ) {
                    self.engines
                        .verdict(&session, ask, verdict)
                        .map_err(|err| ("failed", err.to_string()))?;
                    return Ok(DispatchOutcome::Now(json!({ "ok": true })));
                }
                let ask_id = str_arg(args, "request_id")?.to_owned();
                let answer_str = match args.get("answer") {
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => {
                        serde_json::to_string(other).map_err(|err| ("invalid", err.to_string()))?
                    }
                    None => return Err(("invalid", "Missing answer or verdict.".into())),
                };
                let fut = self
                    .engines
                    .answer(
                        &session,
                        ask_id,
                        &answer_str,
                        request.from_device_id.clone(),
                    )
                    .map_err(|err| ("failed", err.to_string()))?;
                self.spawn_async_reply(request, subject, fut);
                Ok(DispatchOutcome::Async)
            }
            "turn.steer" => {
                let session = self.resolve_engine_session(args)?;
                let text = str_arg(args, "text")?;
                let run_id = args
                    .get("run_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let client_msg_id = args
                    .get("client_message_id")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| random_id("msg_"));
                let input_json = json!({ "text": text }).to_string();
                let fut = self
                    .engines
                    .send(&session, run_id, &input_json, client_msg_id, Vec::new())
                    .map_err(|err| ("failed", err.to_string()))?;
                self.spawn_async_reply(request, subject, fut);
                Ok(DispatchOutcome::Async)
            }
            "turn.stop" => {
                let session = self.resolve_engine_session(args)?;
                let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
                let fut = self
                    .engines
                    .stop(&session, request.from_device_id.clone(), force)
                    .map_err(|err| ("failed", err.to_string()))?;
                self.spawn_async_reply(request, subject, fut);
                Ok(DispatchOutcome::Async)
            }
            "folder.list" => {
                let target = self.authorized_path(str_arg(args, "path")?)?;
                let mut items = Vec::new();
                let entries =
                    std::fs::read_dir(&target).map_err(|err| ("failed", err.to_string()))?;
                for entry in entries.flatten().take(MAX_LIST_ENTRIES) {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let kind = entry
                        .file_type()
                        .ok()
                        .map(|ft| {
                            if ft.is_dir() {
                                "dir"
                            } else if ft.is_symlink() {
                                "link"
                            } else {
                                "file"
                            }
                        })
                        .unwrap_or("other");
                    items.push(json!({ "name": name, "kind": kind }));
                }
                Ok(DispatchOutcome::Now(json!({ "entries": items })))
            }
            "folder.read" => {
                let target = self.authorized_path(str_arg(args, "path")?)?;
                let bytes = std::fs::read(&target).map_err(|err| ("failed", err.to_string()))?;
                let truncated = bytes.len() > MAX_READ_BYTES;
                let slice = if truncated {
                    &bytes[..MAX_READ_BYTES]
                } else {
                    &bytes[..]
                };
                Ok(DispatchOutcome::Now(json!({
                    "text": String::from_utf8_lossy(slice),
                    "truncated": truncated,
                })))
            }
            "changes.get" => {
                let target = self.authorized_path(str_arg(args, "path")?)?;
                let git_meta = match crate::git::info(&target) {
                    Ok(Reply::Git(Some(info))) => json!({
                        "repo_name": info.repo_name,
                        "branch": info.branch,
                        "ahead": info.ahead,
                        "behind": info.behind,
                    }),
                    Ok(_) => Value::Null,
                    Err(err) => return Err(("failed", err.to_string())),
                };
                let status_out = Command::new("git")
                    .arg("-C")
                    .arg(&target)
                    .args(["status", "--porcelain=v1", "-uall"])
                    .output()
                    .map_err(|err| ("failed", err.to_string()))?;
                let mut files = Vec::new();
                if status_out.status.success() {
                    for line in String::from_utf8_lossy(&status_out.stdout)
                        .lines()
                        .take(MAX_LIST_ENTRIES)
                    {
                        if line.len() >= 4 {
                            files.push(json!({
                                "status": line[..2].trim(),
                                "path": line[3..].trim(),
                            }));
                        }
                    }
                }
                let diff_out = Command::new("git")
                    .arg("-C")
                    .arg(&target)
                    .args(["diff", "--no-color"])
                    .output()
                    .ok();
                let (diff_text, truncated) = match diff_out {
                    Some(out) if out.status.success() => {
                        let truncated = out.stdout.len() > MAX_DIFF_BYTES;
                        let slice = if truncated {
                            &out.stdout[..MAX_DIFF_BYTES]
                        } else {
                            &out.stdout[..]
                        };
                        (String::from_utf8_lossy(slice).into_owned(), truncated)
                    }
                    _ => (String::new(), false),
                };
                Ok(DispatchOutcome::Now(json!({
                    "git": git_meta,
                    "files": files,
                    "diff": diff_text,
                    "truncated": truncated,
                })))
            }
            "usage.get" => {
                let runs = self.runs.list();
                Ok(DispatchOutcome::Now(json!({ "runs": runs.len() })))
            }
            _ => Err(("unsupported", format!("Operation {op} is not supported."))),
        }
    }

    fn spawn_async_reply(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
        fut: futures_util::future::BoxFuture<'static, Result<Reply, protocol::HostError>>,
    ) {
        let this = self.clone();
        let request_id = request.request_id.clone();
        let from_device_id = request.from_device_id.clone();
        let op = request.op.clone();
        let subject = subject.to_owned();
        self.runtime.spawn(async move {
            match fut.await {
                Ok(Reply::Engine(raw)) => {
                    let parsed = serde_json::from_str::<Value>(&raw)
                        .unwrap_or_else(|_| json!({ "raw": raw }));
                    this.record_audit(&from_device_id, &op, &subject, "allowed", "");
                    this.reply_ok(&request_id, parsed);
                }
                Ok(_) => {
                    this.record_audit(&from_device_id, &op, &subject, "allowed", "");
                    this.reply_ok(&request_id, json!({ "ok": true }));
                }
                Err(err) => {
                    this.record_audit(&from_device_id, &op, &subject, "refused", "failed");
                    this.reply_error(&request_id, "failed", &err.to_string());
                }
            }
        });
    }

    fn start_host_stream(self: &Arc<Self>) -> Result<DispatchOutcome, (&'static str, String)> {
        let stream_id = random_id("str_");
        let virtual_client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        let seq = Arc::new(AtomicU64::new(1));
        let buffer = Arc::new(Mutex::new(BufferedStreamState {
            ready: false,
            closed: false,
            buffered: Vec::new(),
        }));
        let this = self.clone();
        let sid = stream_id.clone();
        let buf_for_sink = buffer.clone();
        let seq_for_sink = seq.clone();
        self.clients.insert_broadcast_sink(
            virtual_client,
            Arc::new(move |event| {
                let payload = match event {
                    HostEvent::TerminalState { ref id, .. }
                    | HostEvent::TerminalClosed { ref id, .. }
                        if protocol::private_terminal_id(id) =>
                    {
                        return
                    }
                    HostEvent::RunsChanged { running, waiting } => json!({
                        "event": "runs.changed",
                        "running": running,
                        "waiting": waiting,
                        "runs": this.runs_snapshot(),
                    }),
                    HostEvent::TerminalState {
                        id,
                        agent,
                        state,
                        title,
                        cwd,
                        custom_label,
                        resume_command,
                    } => json!({
                        "event": "terminal.state",
                        "id": id,
                        "agent": agent,
                        "state": format!("{state:?}").to_lowercase(),
                        "title": title,
                        "custom_label": custom_label,
                        "resume_command": resume_command,
                        "cwd": cwd.map(|p| p.to_string_lossy().into_owned()),
                    }),
                    HostEvent::TerminalClosed { id, code } => json!({
                        "event": "terminal.closed",
                        "id": id,
                        "code": code,
                    }),
                    HostEvent::RunInterrupted { run_id } => json!({
                        "event": "run.interrupted",
                        "run_id": run_id,
                    }),
                    _ => return,
                };
                let mut guard = lock(&buf_for_sink);
                if guard.closed {
                    return;
                }
                if !guard.ready {
                    guard.buffered.push(payload);
                    return;
                }
                drop(guard);
                let next_seq = seq_for_sink.fetch_add(1, Ordering::Relaxed);
                this.emit_stream(&sid, next_seq, payload);
            }),
        );
        lock(&self.streams).insert(
            stream_id.clone(),
            ActiveStream {
                virtual_client,
                kind: StreamKind::HostEvents,
            },
        );
        let snapshot = json!({
            "status": self.status_snapshot(),
            "runs": self.runs_snapshot(),
            "terminals": self.terminals_snapshot(),
        });
        let this_flush = self.clone();
        let sid_flush = stream_id.clone();
        Ok(DispatchOutcome::Stream {
            result: snapshot,
            stream_id,
            flush: Box::new(move || {
                let pending = {
                    let mut guard = lock(&buffer);
                    guard.ready = true;
                    std::mem::take(&mut guard.buffered)
                };
                for item in pending {
                    let next_seq = seq.fetch_add(1, Ordering::Relaxed);
                    this_flush.emit_stream(&sid_flush, next_seq, item);
                }
            }),
        })
    }

    fn register_terminal_stream(
        &self,
        stream_id: &str,
        virtual_client: u64,
        terminal_id: &str,
        since_seq: Option<u64>,
    ) -> Result<Value, (&'static str, String)> {
        let info = match self
            .terminals
            .attach(virtual_client, terminal_id, since_seq)
        {
            Ok(info) => info,
            Err(err) => {
                self.clients.remove_sink(virtual_client);
                return Err(("not_found", err.to_string()));
            }
        };
        lock(&self.streams).insert(
            stream_id.to_owned(),
            ActiveStream {
                virtual_client,
                kind: StreamKind::Terminal {
                    terminal_id: terminal_id.to_owned(),
                },
            },
        );
        Ok(json!({
            "id": info.id,
            "title": info.title,
            "folder": info.folder.to_string_lossy(),
            "seq": info.seq,
            "running": info.running,
        }))
    }

    fn start_terminal_stream(
        self: &Arc<Self>,
        terminal_id: &str,
        since_seq: Option<u64>,
        viewer: Option<paired_terminal::Viewer>,
    ) -> Result<DispatchOutcome, (&'static str, String)> {
        let stream_id = random_id("str_");
        let virtual_client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        let seq = Arc::new(AtomicU64::new(1));
        let buffer = Arc::new(Mutex::new(BufferedStreamState {
            ready: false,
            closed: false,
            buffered: Vec::new(),
        }));
        let this = self.clone();
        let sid = stream_id.clone();
        let buf_for_sink = buffer.clone();
        let seq_for_sink = seq.clone();
        self.clients.insert_sink(
            virtual_client,
            Arc::new(move |event| {
                if viewer.as_ref().is_some_and(|viewer| !viewer.active(&this)) {
                    let mut guard = lock(&buf_for_sink);
                    if guard.closed {
                        return;
                    }
                    guard.closed = true;
                    guard.buffered.clear();
                    if guard.ready {
                        drop(guard);
                        this.end_terminal_stream(&sid);
                    }
                    return;
                }
                let Some((payload, end_stream)) = terminal_payload(event) else {
                    return;
                };
                let mut guard = lock(&buf_for_sink);
                if guard.closed {
                    return;
                }
                if !guard.ready {
                    guard.buffered.push(payload);
                    if end_stream {
                        guard.closed = true;
                    }
                    return;
                }
                if end_stream {
                    guard.closed = true;
                }
                drop(guard);
                let next_seq = seq_for_sink.fetch_add(1, Ordering::Relaxed);
                this.emit_stream(&sid, next_seq, payload);
                if end_stream {
                    this.end_terminal_stream(&sid);
                }
            }),
        );
        let result =
            self.register_terminal_stream(&stream_id, virtual_client, terminal_id, since_seq)?;
        let this_flush = self.clone();
        let sid_flush = stream_id.clone();
        Ok(DispatchOutcome::Stream {
            result,
            stream_id,
            flush: Box::new(move || {
                // Keep the output sink gated until the snapshot has left the
                // queue. A busy TUI can already be painting the next frame.
                let mut guard = lock(&buffer);
                for item in std::mem::take(&mut guard.buffered) {
                    let next_seq = seq.fetch_add(1, Ordering::Relaxed);
                    this_flush.emit_stream(&sid_flush, next_seq, item);
                }
                let ended = guard.closed;
                guard.ready = true;
                drop(guard);
                if ended {
                    this_flush.emit_stream_close(&sid_flush);
                    this_flush.close_stream(&sid_flush);
                }
            }),
        })
    }

    // Output callbacks can hold both the terminal screen and the sink registry.
    // Release the subscription outside that callback to avoid re-locking either.
    fn end_terminal_stream(self: &Arc<Self>, id: &str) {
        self.emit_stream_close(id);
        let this = self.clone();
        let id = id.to_owned();
        self.runtime.spawn(async move {
            this.close_stream(&id);
        });
    }

    fn authorized_path(&self, raw: &str) -> Result<PathBuf, (&'static str, String)> {
        let path = Path::new(raw);
        if !path.is_absolute()
            || path
                .components()
                .any(|component| matches!(component, Component::ParentDir))
        {
            return Err((
                "denied",
                "Path must be absolute without parent traversal.".into(),
            ));
        }
        let canonical = std::fs::canonicalize(path)
            .map_err(|_| ("not_found", "Folder or file not found.".into()))?;
        let roots = self.authorized_roots();
        if roots.iter().any(|root| canonical.starts_with(root)) {
            Ok(canonical)
        } else {
            Err((
                "denied",
                "That path is not inside an active agent folder.".into(),
            ))
        }
    }

    fn reply_ok(&self, request_id: &str, result: Value) {
        let frame = json!({
            "type": "host.answer",
            "request_id": request_id,
            "ok": true,
            "result": result,
        });
        self.realtime.send_raw(frame.to_string());
    }

    fn reply_ok_stream(&self, request_id: &str, result: Value, stream_id: &str) {
        let frame = json!({
            "type": "host.answer",
            "request_id": request_id,
            "ok": true,
            "result": result,
            "stream_id": stream_id,
        });
        self.realtime.send_raw(frame.to_string());
    }

    fn reply_error(&self, request_id: &str, code: &str, message: &str) {
        let frame = json!({
            "type": "host.answer",
            "request_id": request_id,
            "ok": false,
            "error": { "code": code, "message": message },
        });
        self.realtime.send_raw(frame.to_string());
    }

    fn emit_stream(&self, stream_id: &str, seq: u64, data: Value) {
        let frame = json!({
            "type": "host.stream",
            "stream_id": stream_id,
            "seq": seq,
            "data": data,
        });
        self.realtime.send_raw(frame.to_string());
    }

    fn emit_stream_close(&self, stream_id: &str) {
        let frame = json!({
            "type": "host.stream_close",
            "stream_id": stream_id,
        });
        self.realtime.send_raw(frame.to_string());
    }

    fn record_audit(
        &self,
        from_device_id: &str,
        op: &str,
        subject: &str,
        outcome: &str,
        detail: &str,
    ) {
        let entry = RemoteAuditEntry {
            at_ms: now_ms(),
            from_device_id: from_device_id.to_owned(),
            op: op.to_owned(),
            subject: subject.to_owned(),
            outcome: outcome.to_owned(),
            detail: detail.to_owned(),
        };
        let Ok(line) = serde_json::to_string(&entry) else {
            return;
        };
        let _guard = lock(&self.audit_lock);
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.audit_path)
        {
            let _ = writeln!(file, "{line}");
        }
    }

    fn prune_audit(&self) {
        let _guard = lock(&self.audit_lock);
        let Ok(raw) = std::fs::read_to_string(&self.audit_path) else {
            return;
        };
        let cutoff = now_ms().saturating_sub(AUDIT_KEEP_MS);
        let kept: Vec<String> = raw
            .lines()
            .filter_map(|line| serde_json::from_str::<RemoteAuditEntry>(line).ok())
            .filter(|entry| entry.at_ms >= cutoff)
            .filter_map(|entry| serde_json::to_string(&entry).ok())
            .collect();
        let _ = std::fs::write(
            &self.audit_path,
            kept.join("\n") + if kept.is_empty() { "" } else { "\n" },
        );
    }
}

fn compact_args(args: &Value) -> Vec<u8> {
    if args.is_null() {
        return b"{}".to_vec();
    }
    serde_json::to_vec(args).unwrap_or_else(|_| b"{}".to_vec())
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, (&'static str, String)> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ("invalid", format!("Missing {key}.")))
}

fn u16_arg(args: &Value, key: &str) -> Result<u16, (&'static str, String)> {
    args.get(key)
        .and_then(Value::as_u64)
        .and_then(|value| u16::try_from(value).ok())
        .filter(|&value| value > 0)
        .ok_or_else(|| ("invalid", format!("Invalid {key}.")))
}

fn subject_of(op: &str, args: &Value) -> String {
    match op {
        "terminal.input" => {
            let bytes = args.get("data").and_then(Value::as_str).map_or(0, str::len);
            let id = args.get("id").and_then(Value::as_str).unwrap_or("");
            format!("{id}: input, {bytes} bytes")
        }
        "terminal.resize" | "terminal.close" | "terminal.attach" => args
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        "terminal.open" => args
            .get("folder")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        "folder.list" | "folder.read" | "changes.get" => args
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        "approval.answer" | "turn.steer" | "turn.stop" => args
            .get("session")
            .or_else(|| args.get("run_id"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clients::Clients;
    use crate::journal::Journal;
    use crate::notify::Notices;
    use crate::processes::Processes;
    use crate::realtime::MemoryVault;
    use protocol::HostSettingsPatch;
    use session::ProofKey;
    use tokio::sync::mpsc;

    #[cfg(unix)]
    include!("paired_terminal_test.rs");

    fn harness(
        dir: &Path,
        runtime: &tokio::runtime::Runtime,
    ) -> (
        Arc<RemoteControl>,
        Arc<Settings>,
        Arc<Clients>,
        mpsc::UnboundedReceiver<String>,
    ) {
        let (remote, settings, clients) =
            device_fixture(dir, runtime, "https://misty.test", "paired-account");
        let (tx, rx) = mpsc::unbounded_channel();
        remote.realtime.set_test_outgoing(tx);
        remote.set_device_id(Some("dev-computer".to_owned()));
        (remote, settings, clients, rx)
    }

    fn device_fixture(
        dir: &Path,
        runtime: &tokio::runtime::Runtime,
        origin: &str,
        account: &str,
    ) -> (Arc<RemoteControl>, Arc<Settings>, Arc<Clients>) {
        let clients = Arc::new(Clients::default());
        let journal = Arc::new(Journal::new(dir.join("runs")));
        let settings = Arc::new(Settings::load(dir.join("settings.json")));
        let notices = Arc::new(Notices::native(settings.clone()));
        let runs = Runs::new(
            journal,
            clients.clone(),
            notices,
            dir.join("api.sock"),
            None,
        );
        let processes = Processes::new(clients.clone(), runs.clone());
        let engines = Engines::new(
            clients.clone(),
            runs.clone(),
            processes,
            runtime.handle().clone(),
        );
        let terminals = Terminals::new(clients.clone());
        let realtime = Realtime::new(
            &protocol::paths::session_name(origin, account),
            Arc::new(MemoryVault::new()),
            Arc::new(|_| {}),
            Arc::new(|| 0),
        );
        let remote = RemoteControl::new(
            dir,
            settings.clone(),
            clients.clone(),
            runs,
            terminals,
            engines,
            realtime,
            runtime.handle().clone(),
        );
        (remote, settings, clients)
    }

    fn signed_frame(
        key: &ProofKey,
        request_id: &str,
        from_device_id: &str,
        target: &str,
        op: &str,
        args: Value,
    ) -> Value {
        let args_bytes = compact_args(&args);
        let proof = key
            .host_proof(&session::HostRequest {
                request_id,
                target_device_id: target,
                op,
                args: &args_bytes,
                issued_at: now_secs(),
            })
            .unwrap();
        json!({
            "type": "host.request",
            "request_id": request_id,
            "from_device_id": from_device_id,
            "from_jkt": key.thumbprint(),
            "op": op,
            "args": args,
            "proof": proof,
        })
    }

    #[test]
    fn remote_control_enforces_two_factor_proof_replay_tofu_and_audit() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (remote, settings, _clients, mut rx) = harness(dir.path(), &runtime);
        remote.send_hello();
        let hello: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(hello["remote_control"], false);
        let phone = ProofKey::generate().unwrap();

        let term_no_2fa = signed_frame(
            &phone,
            "req_0123456789abcde0",
            "dev-phone",
            "dev-computer",
            "terminal.list",
            json!({}),
        );
        remote.handle_frame(&term_no_2fa);
        let denied: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(denied["error"]["code"], "remote_control_off");
        settings
            .apply(protocol::HostSettingsPatch {
                remote_control: Some(true),
                ..Default::default()
            })
            .unwrap();
        remote.handle_frame(&term_no_2fa);
        let reply: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(reply["ok"], false);
        assert_eq!(reply["error"]["code"], "two_factor_required");

        let mut term_with_2fa = signed_frame(
            &phone,
            "req_0123456789abcde1",
            "dev-phone",
            "dev-computer",
            "terminal.list",
            json!({}),
        );
        term_with_2fa["two_factor_verified"] = json!(true);
        remote.handle_frame(&term_with_2fa);
        let reply: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(reply["ok"], true);

        let req = signed_frame(
            &phone,
            "req_0123456789abcdef",
            "dev-phone",
            "dev-computer",
            "status.get",
            json!({}),
        );
        remote.handle_frame(&req);
        let reply: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(reply["ok"], true);

        remote.handle_frame(&req);
        let replay: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(replay["ok"], false);
        assert_eq!(replay["error"]["code"], "invalid_proof");

        let other_phone = ProofKey::generate().unwrap();
        let changed = signed_frame(
            &other_phone,
            "req_abcdef0123456789",
            "dev-phone",
            "dev-computer",
            "status.get",
            json!({}),
        );
        remote.handle_frame(&changed);
        let refused: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(refused["ok"], false);
        assert_eq!(refused["error"]["code"], "device_key_changed");

        remote
            .trust("dev-phone".to_owned(), other_phone.thumbprint().to_owned())
            .unwrap();
        let allowed = signed_frame(
            &other_phone,
            "req_fedcba9876543210",
            "dev-phone",
            "dev-computer",
            "status.get",
            json!({}),
        );
        remote.handle_frame(&allowed);
        let ok: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(ok["ok"], true);

        let mut secret_input = signed_frame(
            &other_phone,
            "req_1122334455667788",
            "dev-phone",
            "dev-computer",
            "terminal.input",
            json!({ "id": "t1", "data": "super-secret-password\n" }),
        );
        secret_input["two_factor_verified"] = json!(true);
        remote.handle_frame(&secret_input);
        let _ = rx.try_recv().unwrap();
        let audit = remote.audit(20);
        assert!(audit.len() >= 5);
        assert!(audit[0].subject.contains("input, 22 bytes"));
        assert!(!audit[0].subject.contains("super-secret-password"));

        let mut traversal = signed_frame(
            &other_phone,
            "req_9988776655443322",
            "dev-phone",
            "dev-computer",
            "folder.read",
            json!({ "path": "/etc/../etc/passwd" }),
        );
        traversal["two_factor_verified"] = json!(true);
        remote.handle_frame(&traversal);
        let denied: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(denied["ok"], false);
        assert_eq!(denied["error"]["code"], "denied");
    }

    #[test]
    fn host_subscribe_streams_live_events_and_closes_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (remote, settings, clients, mut rx) = harness(dir.path(), &runtime);
        settings
            .apply(HostSettingsPatch {
                remote_control: Some(true),
                ..Default::default()
            })
            .unwrap();
        let phone = ProofKey::generate().unwrap();
        let sub = signed_frame(
            &phone,
            "req_sub_0123456789ab",
            "dev-phone",
            "dev-computer",
            "host.subscribe",
            json!({}),
        );
        remote.handle_frame(&sub);
        let answer: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(answer["ok"], true);
        let stream_id = answer["stream_id"].as_str().unwrap().to_owned();
        assert!(stream_id.starts_with("str_"));
        assert_eq!(answer["result"]["status"]["remote_control"], true);

        clients.broadcast(HostEvent::RunsChanged {
            running: 2,
            waiting: 1,
        });
        let streamed: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(streamed["type"], "host.stream");
        assert_eq!(streamed["stream_id"], stream_id);
        assert_eq!(streamed["seq"], 1);
        assert_eq!(streamed["data"]["event"], "runs.changed");
        assert_eq!(streamed["data"]["running"], 2);
        assert_eq!(streamed["data"]["waiting"], 1);

        remote.handle_frame(&json!({
            "type": "host.stream_close",
            "stream_id": stream_id,
        }));
        clients.broadcast(HostEvent::RunsChanged {
            running: 0,
            waiting: 0,
        });
        assert!(rx.try_recv().is_err());
    }
}
