use std::io::{BufRead, BufReader, Read as _, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use protocol::{AgentState, HostError, Reply, RunState, WorktreeRequest};
use interprocess::TryClone as _;
use serde_json::{json, Value};

use crate::herdr::ipc::{self, LocalStream};
use crate::runs::{Runs, Scope};

const MOST_LINE: usize = 64 * 1024;
const MOST_WAIT: Duration = Duration::from_secs(600);
const NOTICE_GAP: Duration = Duration::from_secs(10);
const MOST_OUTPUT: u64 = 64 * 1024;
const PROMPT_MOST: usize = 2000;
pub(crate) const SOCKET_ENV: &str = "MISTY_HOST_API";
pub(crate) const TOKEN_ENV: &str = "MISTY_HOST_TOKEN";

pub(crate) struct Api {
    runs: Arc<Runs>,
    worktrees: Arc<crate::git::Worktrees>,
    terminals: Arc<crate::terminals::Terminals>,
    plugins: Option<Arc<crate::plugins::Plugins>>,
    runtime: tokio::runtime::Handle,
    noticed: Mutex<std::collections::HashMap<String, Instant>>,
}

#[derive(Debug)]
struct Failure {
    code: &'static str,
    message: String,
}

fn failure(code: &'static str, message: impl Into<String>) -> Failure {
    Failure {
        code,
        message: message.into(),
    }
}

fn state_name(state: RunState) -> &'static str {
    match state {
        RunState::Running => "working",
        RunState::Waiting => "waiting",
        RunState::Exited => "done",
        RunState::Interrupted | RunState::Resumed => "interrupted",
    }
}

fn agent_state_name(state: AgentState) -> &'static str {
    match state {
        AgentState::Idle => "idle",
        AgentState::Working => "working",
        AgentState::Blocked => "blocked",
        AgentState::Unknown => "unknown",
    }
}

fn parse_agent_state(raw: &str) -> Option<AgentState> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "idle" | "done" => Some(AgentState::Idle),
        "working" | "running" => Some(AgentState::Working),
        "blocked" | "waiting" => Some(AgentState::Blocked),
        "unknown" | "clear" => Some(AgentState::Unknown),
        _ => None,
    }
}

fn host_failure(error: HostError) -> Failure {
    match error {
        HostError::NotFound(why) => failure("not_found", why),
        HostError::Denied(why) => failure("not_allowed", why),
        HostError::Failed(why) => failure("failed", why),
        other => failure("failed", other.to_string()),
    }
}

fn granted(scope: &Scope, path: &Path, write: bool) -> bool {
    let place = crate::git::place(path);
    scope
        .grants
        .iter()
        .any(|(root, writes)| (!write || *writes) && place.starts_with(crate::git::place(root)))
}

fn path_param(params: &Value, name: &str) -> Result<PathBuf, Failure> {
    let raw = params[name]
        .as_str()
        .filter(|raw| !raw.is_empty())
        .ok_or_else(|| failure("bad_request", format!("say which {name}")))?;
    crate::git::checked_path(Path::new(raw), name).map_err(host_failure)
}

fn within(scope: &Scope, paths: &[&Path], write: bool) -> Result<(), Failure> {
    match paths.iter().find(|path| !granted(scope, path, write)) {
        None => Ok(()),
        Some(path) => Err(failure(
            "not_allowed",
            format!(
                "{} isn't in a folder this run may {}",
                path.display(),
                if write { "change" } else { "read" }
            ),
        )),
    }
}

fn git_info(scope: &Scope, params: &Value) -> Result<Value, Failure> {
    let path = path_param(params, "path")?;
    within(scope, &[&path], false)?;
    match crate::git::info(&path).map_err(host_failure)? {
        Reply::Git(info) => Ok(json!({ "git": info })),
        _ => Err(failure("failed", "Git didn't answer")),
    }
}

fn in_scope(scope: &Scope, account: &str, space: Option<&str>) -> bool {
    scope.account == account && scope.space.is_some() && scope.space.as_deref() == space
}

impl Api {
    #[cfg(test)]
    pub(crate) fn new(
        runs: Arc<Runs>,
        worktrees: Arc<crate::git::Worktrees>,
        runtime: tokio::runtime::Handle,
    ) -> Arc<Self> {
        Self::with_terminals(
            runs,
            worktrees,
            crate::terminals::Terminals::new(Arc::default()),
            runtime,
        )
    }

    #[cfg(test)]
    pub(crate) fn with_terminals(
        runs: Arc<Runs>,
        worktrees: Arc<crate::git::Worktrees>,
        terminals: Arc<crate::terminals::Terminals>,
        runtime: tokio::runtime::Handle,
    ) -> Arc<Self> {
        Arc::new(Self {
            runs,
            worktrees,
            terminals,
            plugins: None,
            runtime,
            noticed: Mutex::new(Default::default()),
        })
    }

    pub(crate) fn with_terminals_and_plugins(
        runs: Arc<Runs>,
        worktrees: Arc<crate::git::Worktrees>,
        terminals: Arc<crate::terminals::Terminals>,
        plugins: Arc<crate::plugins::Plugins>,
        runtime: tokio::runtime::Handle,
    ) -> Arc<Self> {
        Arc::new(Self {
            runs,
            worktrees,
            terminals,
            plugins: Some(plugins),
            runtime,
            noticed: Mutex::new(Default::default()),
        })
    }

    pub(crate) fn bind(self: &Arc<Self>, socket: &Path) -> std::io::Result<()> {
        crate::herdr::socket_paths::prepare_socket_path(socket)?;
        let listener = ipc::bind_private_local_listener(socket)?;
        crate::herdr::socket_paths::restrict_socket_permissions(socket)?;
        let api = self.clone();
        crate::herdr::thread_spawn::spawn_named("misty-host-api", move || {
            for stream in crate::herdr::ipc::incoming(&listener) {
                let Ok(stream) = stream else { continue };
                let api = api.clone();
                let _ =
                    crate::herdr::thread_spawn::spawn_named("misty-host-api-client", move || {
                        api.serve(stream)
                    });
            }
        })?;
        Ok(())
    }

    fn serve(&self, stream: LocalStream) {
        if let Err(reason) = crate::peer::same_user(&stream) {
            tracing::warn!(event = "host.api.refused", %reason, "refused an API connection");
            return;
        }
        let Ok(mut writer) = stream.try_clone() else {
            return;
        };
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        loop {
            line.clear();
            match (&mut reader)
                .take(MOST_LINE as u64 + 1)
                .read_line(&mut line)
            {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
            if line.len() > MOST_LINE {
                let _ = answer(
                    &mut writer,
                    Value::Null,
                    Err(failure("too_long", "that request is too long")),
                );
                return;
            }
            let request: Value = match serde_json::from_str(line.trim()) {
                Ok(value) => value,
                Err(error) => {
                    let _ = answer(
                        &mut writer,
                        Value::Null,
                        Err(failure("bad_request", error.to_string())),
                    );
                    continue;
                }
            };
            let id = request.get("id").cloned().unwrap_or(Value::Null);
            let method = request["method"].as_str().unwrap_or("").to_owned();
            let params = request.get("params").cloned().unwrap_or(Value::Null);
            let scope = request["token"]
                .as_str()
                .and_then(|token| self.runs.scope_of(token));
            let Some(scope) = scope else {
                let _ = answer(
                    &mut writer,
                    id,
                    Err(failure(
                        "not_allowed",
                        "that token isn't a run's of this device",
                    )),
                );
                continue;
            };
            if method == "events.subscribe" {
                self.subscribe(&mut writer, id, &scope, &params);
                return;
            }
            let result = self.call(&scope, &method, &params);
            if answer(&mut writer, id, result).is_err() {
                return;
            }
        }
    }

    fn call(&self, scope: &Scope, method: &str, params: &Value) -> Result<Value, Failure> {
        if method.starts_with("terminal.")
            && params["id"].as_str().is_some_and(|id| protocol::private_terminal_id(id))
        {
            return Err(failure("denied", "That terminal is local to its desktop window."));
        }
        match method {
            "ping" => Ok(json!({ "pong": true, "version": crate::server::VERSION })),
            "agent.list" => Ok(json!({ "agents": self.list(scope) })),
            "agent.wait" => self.wait(scope, params),
            "notification.show" => self.notice(scope, params),
            "output.wait" => self.output(scope, params),
            "worktree.list" | "worktree.add" | "worktree.remove" => {
                self.worktree(scope, method, params)
            }
            "git.info" => git_info(scope, params),
            "agent.prompt" => self.prompt(scope, params),
            "terminal.list" => Ok(json!({ "terminals": self.terminal_list() })),
            "terminal.spawn" => self.terminal_spawn(scope, params),
            "terminal.prompt" => self.terminal_prompt(params),
            "terminal.read" => self.terminal_read(params),
            "terminal.wait" => self.terminal_wait(params),
            "terminal.close" => self.terminal_close(params),
            "terminal.resize" => self.terminal_resize(params),
            "terminal.split" => self.terminal_split(scope, params),
            "terminal.label" => self.terminal_label(params),
            "terminal.resume" => self.terminal_resume(params),
            "status.report" => self.status_report(params),
            "schema" => Ok(api_schema()),
            "plugin.list" => self.plugin_list(),
            "plugin.install" => self.plugin_install(params),
            "plugin.remove" | "plugin.uninstall" => self.plugin_uninstall(params),
            "plugin.enable" => self.plugin_toggle(params, true),
            "plugin.disable" => self.plugin_toggle(params, false),
            "" => Err(failure("bad_request", "say which method")),
            other => Err(failure("unknown_method", format!("there is no {other}"))),
        }
    }

    fn worktree(&self, scope: &Scope, method: &str, params: &Value) -> Result<Value, Failure> {
        let request = match method {
            "worktree.list" => {
                let repo = path_param(params, "repo")?;
                within(scope, &[&repo], false)?;
                let (root, common) = crate::git::repository(&repo).map_err(host_failure)?;
                within(scope, &[&root, &common], false)?;
                WorktreeRequest::List { repo }
            }
            "worktree.add" => {
                let repo = path_param(params, "repo")?;
                let path = path_param(params, "path")?;
                within(scope, &[&repo, &path], true)?;
                let (root, common) = crate::git::repository(&repo).map_err(host_failure)?;
                within(scope, &[&root, &common], true)?;
                let text = |name: &str| params[name].as_str().map(str::to_owned);
                WorktreeRequest::Add {
                    repo,
                    branch: text("branch"),
                    new_branch: params["new_branch"].as_bool().unwrap_or(false),
                    base: text("base"),
                    path: Some(path),
                }
            }
            _ => {
                let path = path_param(params, "path")?;
                within(scope, &[&path], true)?;
                let (root, common) = crate::git::repository(&path).map_err(host_failure)?;
                within(scope, &[&root, &common], true)?;
                WorktreeRequest::Remove {
                    path,
                    force: params["force"].as_bool().unwrap_or(false),
                }
            }
        };
        let writable: Vec<PathBuf> = scope
            .grants
            .iter()
            .filter(|(_, writes)| *writes)
            .map(|(root, _)| root.clone())
            .collect();
        let confined = (method != "worktree.list").then_some(writable.as_slice());
        match self
            .worktrees
            .handle_within(request, confined)
            .map_err(host_failure)?
        {
            Reply::Worktrees(worktrees) => Ok(json!({ "worktrees": worktrees })),
            Reply::Worktree(worktree) => Ok(json!({ "worktree": worktree })),
            _ => Ok(json!({ "removed": true })),
        }
    }

    fn list(&self, scope: &Scope) -> Vec<Value> {
        self.runs
            .list()
            .into_iter()
            .filter(|run| {
                let meta = self.runs.meta(&run.run_id);
                meta.is_some_and(|meta| {
                    in_scope(
                        scope,
                        &meta.account,
                        run.thread.as_ref().map(|t| t.space.as_str()),
                    )
                })
            })
            .map(|run| {
                json!({
                    "run_id": run.run_id,
                    "agent": run.agent,
                    "engine": run.engine,
                    "state": state_name(run.state),
                    "channel": run.thread.as_ref().map(|thread| &thread.channel),
                    "thread": run.thread.as_ref().map(|thread| &thread.thread),
                    "yours": run.run_id == scope.run_id,
                    "started_at_ms": run.started_at_ms,
                })
            })
            .collect()
    }

    fn visible(&self, scope: &Scope, run_id: &str) -> Option<RunState> {
        let meta = self.runs.meta(run_id)?;
        let space = meta.thread.as_ref().map(|thread| thread.space.as_str());
        (in_scope(scope, &meta.account, space) && meta.forgotten_at_ms.is_none())
            .then_some(meta.state)
    }

    fn wait(&self, scope: &Scope, params: &Value) -> Result<Value, Failure> {
        let run_id = params["run_id"]
            .as_str()
            .ok_or_else(|| failure("bad_request", "say which run_id to wait for"))?
            .to_owned();
        let until = params["until"].as_str().unwrap_or("done").to_owned();
        if !matches!(until.as_str(), "done" | "waiting" | "change") {
            return Err(failure("bad_request", "until is done, waiting or change"));
        }
        let timeout = params["timeout_ms"]
            .as_u64()
            .map(Duration::from_millis)
            .unwrap_or(MOST_WAIT)
            .min(MOST_WAIT);
        let mut changes = self.runs.subscribe();
        let first = self.visible(scope, &run_id).ok_or_else(|| {
            failure(
                "not_found",
                format!("{run_id} isn't an agent of this Space"),
            )
        })?;
        let met = |state: RunState, changed: bool| match until.as_str() {
            "done" => matches!(
                state,
                RunState::Exited | RunState::Interrupted | RunState::Resumed
            ),
            "waiting" => state == RunState::Waiting,
            _ => changed,
        };
        if met(first, false) {
            return Ok(json!({ "run_id": run_id, "state": state_name(first), "timed_out": false }));
        }
        let waited = self.runtime.block_on(async {
            tokio::time::timeout(timeout, async {
                loop {
                    match changes.recv().await {
                        Ok(change) if change.run_id == run_id => {
                            if met(change.state, true) {
                                return Some(change.state);
                            }
                        }
                        Ok(_) => {}
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            if let Some(state) = self.visible(scope, &run_id) {
                                if met(state, state != first) {
                                    return Some(state);
                                }
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
                    }
                }
            })
            .await
        });
        let state = self.visible(scope, &run_id).unwrap_or(first);
        Ok(json!({
            "run_id": run_id,
            "timed_out": waited.is_err(),
            "state": state_name(waited.ok().flatten().unwrap_or(state)),
        }))
    }

    fn terminal_list(&self) -> Vec<Value> {
        self.terminals
            .list()
            .into_iter()
            .map(|info| {
                json!({
                    "id": info.id,
                    "folder": info.folder,
                    "cwd": info.cwd,
                    "title": info.title,
                    "custom_label": info.custom_label,
                    "agent": info.agent,
                    "state": agent_state_name(info.state),
                    "running": info.running,
                    "seq": info.seq,
                    "resume_command": info.resume_command,
                })
            })
            .collect()
    }

    fn terminal_spawn(&self, scope: &Scope, params: &Value) -> Result<Value, Failure> {
        let folder = path_param(params, "folder")?;
        within(scope, &[&folder], false)?;
        let id = params["id"]
            .as_str()
            .filter(|raw| !raw.trim().is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                static COUNTER: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(1);
                let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                format!("api-term-{seq}")
            });
        let cols = params["cols"].as_u64().unwrap_or(100).clamp(20, 400) as u16;
        let rows = params["rows"].as_u64().unwrap_or(30).clamp(5, 200) as u16;
        let info = self
            .terminals
            .open(
                0,
                crate::terminals::OpenRequest {
                    id: id.clone(),
                    account: None,
                    window: "api".to_owned(),
                    folder,
                    lent: scope.grants.clone(),
                    engine_folders: Vec::new(),
                    env: Vec::new(),
                    cols,
                    rows,
                },
            )
            .map_err(host_failure)?;
        if let Some(command) = params["command"].as_str().filter(|cmd| !cmd.is_empty()) {
            let mut bytes = command.as_bytes().to_vec();
            if !bytes.ends_with(b"\n") {
                bytes.push(b'\n');
            }
            self.terminals.write(&id, bytes).map_err(host_failure)?;
        }
        Ok(json!({ "terminal": info }))
    }

    fn terminal_prompt(&self, params: &Value) -> Result<Value, Failure> {
        let id = params["id"]
            .as_str()
            .filter(|raw| !raw.is_empty())
            .ok_or_else(|| failure("bad_request", "say which terminal id"))?;
        let text = params["text"]
            .as_str()
            .ok_or_else(|| failure("bad_request", "say what text to send"))?;
        let submit = params["submit"].as_bool().unwrap_or(true);
        let mut bytes = text.as_bytes().to_vec();
        if submit && !bytes.ends_with(b"\n") && !bytes.ends_with(b"\r") {
            bytes.push(b'\n');
        }
        self.terminals.write(id, bytes).map_err(host_failure)?;
        Ok(json!({ "id": id, "written": true }))
    }

    fn terminal_read(&self, params: &Value) -> Result<Value, Failure> {
        let id = params["id"]
            .as_str()
            .filter(|raw| !raw.is_empty())
            .ok_or_else(|| failure("bad_request", "say which terminal id"))?;
        let lines = params["lines"].as_u64().unwrap_or(100) as usize;
        let text = self.terminals.read_text(id, lines).map_err(host_failure)?;
        Ok(json!({ "id": id, "text": text }))
    }

    fn terminal_wait(&self, params: &Value) -> Result<Value, Failure> {
        let id = params["id"]
            .as_str()
            .filter(|raw| !raw.is_empty())
            .ok_or_else(|| failure("bad_request", "say which terminal id"))?;
        let pattern = params["pattern"].as_str().filter(|p| !p.is_empty());
        let wanted_state = params["state"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase);
        if let Some(ref st) = wanted_state {
            if !matches!(st.as_str(), "idle" | "working" | "blocked" | "done") {
                return Err(failure(
                    "bad_request",
                    "state must be idle, working, blocked, or done",
                ));
            }
        }
        let lines = params["lines"].as_u64().unwrap_or(100) as usize;
        let timeout = params["timeout_ms"]
            .as_u64()
            .map(Duration::from_millis)
            .unwrap_or(Duration::from_secs(30))
            .min(MOST_WAIT);
        let deadline = Instant::now() + timeout;
        loop {
            let text = self.terminals.read_text(id, lines).map_err(host_failure)?;
            let info = self.terminals.info_of(id).map_err(host_failure)?;
            let running = info.running;
            let state_str = agent_state_name(info.state);
            let pattern_matched = pattern.is_some_and(|needle| text.contains(needle));
            let state_matched = wanted_state.as_deref().is_some_and(|target| match target {
                "done" => !running || info.state == AgentState::Idle,
                "idle" => info.state == AgentState::Idle,
                "working" => info.state == AgentState::Working,
                "blocked" => info.state == AgentState::Blocked,
                _ => false,
            });
            let satisfied = match (pattern.is_some(), wanted_state.is_some()) {
                (true, true) => pattern_matched && state_matched,
                (true, false) => pattern_matched,
                (false, true) => state_matched,
                (false, false) => !running,
            };
            if satisfied || !running {
                return Ok(json!({
                    "id": id,
                    "matched": satisfied,
                    "running": running,
                    "state": state_str,
                    "agent": info.agent,
                    "timed_out": false,
                    "text": text,
                }));
            }
            if Instant::now() >= deadline {
                return Ok(json!({
                    "id": id,
                    "matched": false,
                    "running": running,
                    "state": state_str,
                    "agent": info.agent,
                    "timed_out": true,
                    "text": text,
                }));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn terminal_close(&self, params: &Value) -> Result<Value, Failure> {
        let id = params["id"]
            .as_str()
            .filter(|raw| !raw.is_empty())
            .ok_or_else(|| failure("bad_request", "say which terminal id"))?;
        let _ = self.terminals.info_of(id).map_err(host_failure)?;
        self.terminals.close(id);
        Ok(json!({ "id": id, "closed": true }))
    }

    fn terminal_resize(&self, params: &Value) -> Result<Value, Failure> {
        let id = params["id"]
            .as_str()
            .filter(|raw| !raw.is_empty())
            .ok_or_else(|| failure("bad_request", "say which terminal id"))?;
        let cols = params["cols"]
            .as_u64()
            .ok_or_else(|| failure("bad_request", "say cols"))?
            .clamp(2, 500) as u16;
        let rows = params["rows"]
            .as_u64()
            .ok_or_else(|| failure("bad_request", "say rows"))?
            .clamp(2, 300) as u16;
        self.terminals.resize(id, cols, rows).map_err(host_failure)?;
        Ok(json!({ "id": id, "cols": cols, "rows": rows }))
    }

    fn terminal_split(&self, scope: &Scope, params: &Value) -> Result<Value, Failure> {
        let parent_id = params["id"]
            .as_str()
            .filter(|raw| !raw.is_empty())
            .ok_or_else(|| failure("bad_request", "say which terminal id to split"))?;
        let direction = params["direction"]
            .as_str()
            .filter(|d| matches!(*d, "horizontal" | "vertical"))
            .unwrap_or("horizontal");
        let parent = self.terminals.info_of(parent_id).map_err(host_failure)?;
        let folder = parent.cwd.unwrap_or(parent.folder);
        within(scope, &[&folder], false)?;
        let cols = params["cols"].as_u64().unwrap_or(100).clamp(20, 400) as u16;
        let rows = params["rows"].as_u64().unwrap_or(30).clamp(5, 200) as u16;
        let new_id = params["new_id"]
            .as_str()
            .filter(|raw| !raw.trim().is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                static SPLIT_COUNTER: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(1);
                let seq = SPLIT_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                format!("{parent_id}-split-{seq}")
            });
        let info = self
            .terminals
            .open(
                0,
                crate::terminals::OpenRequest {
                    id: new_id.clone(),
                    account: parent.account,
                    window: parent.window,
                    folder,
                    lent: scope.grants.clone(),
                    engine_folders: Vec::new(),
                    env: Vec::new(),
                    cols,
                    rows,
                },
            )
            .map_err(host_failure)?;
        if let Some(command) = params["command"].as_str().filter(|cmd| !cmd.is_empty()) {
            let mut bytes = command.as_bytes().to_vec();
            if !bytes.ends_with(b"\n") {
                bytes.push(b'\n');
            }
            self.terminals.write(&new_id, bytes).map_err(host_failure)?;
        }
        Ok(json!({
            "parent_id": parent_id,
            "direction": direction,
            "terminal": info,
        }))
    }

    fn terminal_label(&self, params: &Value) -> Result<Value, Failure> {
        let id = params["id"]
            .as_str()
            .filter(|raw| !raw.is_empty())
            .ok_or_else(|| failure("bad_request", "say which terminal id"))?;
        let label = params["label"].as_str().map(str::to_owned);
        let info = self.terminals.set_label(id, label).map_err(host_failure)?;
        Ok(json!({ "id": info.id, "custom_label": info.custom_label }))
    }

    fn terminal_resume(&self, params: &Value) -> Result<Value, Failure> {
        let id = params["id"]
            .as_str()
            .filter(|raw| !raw.is_empty())
            .ok_or_else(|| failure("bad_request", "say which terminal id"))?;
        let argv = self.terminals.resume_agent(id).map_err(host_failure)?;
        Ok(json!({ "id": id, "command": argv }))
    }

    fn status_report(&self, params: &Value) -> Result<Value, Failure> {
        let id = params["id"]
            .as_str()
            .filter(|raw| !raw.is_empty())
            .ok_or_else(|| failure("bad_request", "say which terminal id"))?;
        let raw_state = params["state"]
            .as_str()
            .ok_or_else(|| failure("bad_request", "say which state (idle, working, blocked, done, clear)"))?;
        let state = parse_agent_state(raw_state).ok_or_else(|| {
            failure(
                "bad_request",
                "state must be idle, working, blocked, done, or clear",
            )
        })?;
        let agent = params["agent"]
            .as_str()
            .or_else(|| params["app"].as_str())
            .map(str::to_owned);
        let info = self
            .terminals
            .report_status(id, state, agent)
            .map_err(host_failure)?;
        Ok(json!({
            "id": info.id,
            "agent": info.agent,
            "state": agent_state_name(info.state),
        }))
    }

    fn plugin_list(&self) -> Result<Value, Failure> {
        let Some(plugins) = self.plugins.as_ref() else {
            return Ok(json!({ "plugins": [] }));
        };
        Ok(json!({ "plugins": plugins.list() }))
    }

    fn plugin_install(&self, params: &Value) -> Result<Value, Failure> {
        let plugins = self
            .plugins
            .as_ref()
            .ok_or_else(|| failure("not_available", "plugins are not enabled on this host"))?;
        let source = params["source"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| failure("bad_request", "say which plugin source folder or Git URL"))?;
        let name = params["name"].as_str();
        let list = plugins.install(source, name).map_err(host_failure)?;
        Ok(json!({ "plugins": list }))
    }

    fn plugin_uninstall(&self, params: &Value) -> Result<Value, Failure> {
        let plugins = self
            .plugins
            .as_ref()
            .ok_or_else(|| failure("not_available", "plugins are not enabled on this host"))?;
        let name = params["name"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| failure("bad_request", "say which plugin name"))?;
        let list = plugins.uninstall(name).map_err(host_failure)?;
        Ok(json!({ "plugins": list }))
    }

    fn plugin_toggle(&self, params: &Value, enabled: bool) -> Result<Value, Failure> {
        let plugins = self
            .plugins
            .as_ref()
            .ok_or_else(|| failure("not_available", "plugins are not enabled on this host"))?;
        let name = params["name"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| failure("bad_request", "say which plugin name"))?;
        let list = plugins.toggle(name, enabled).map_err(host_failure)?;
        Ok(json!({ "plugins": list }))
    }

    fn notice(&self, scope: &Scope, params: &Value) -> Result<Value, Failure> {
        let title = params["title"]
            .as_str()
            .filter(|title| !title.trim().is_empty())
            .ok_or_else(|| failure("bad_request", "a notice needs a title"))?;
        let body = params["body"].as_str().unwrap_or("");
        {
            let now = Instant::now();
            let mut noticed = self.noticed.lock().unwrap_or_else(PoisonError::into_inner);
            noticed.retain(|_, at| now.saturating_duration_since(*at) < NOTICE_GAP);
            if noticed.contains_key(&scope.run_id) {
                return Err(failure("too_soon", "one notice every ten seconds"));
            }
            noticed.insert(scope.run_id.clone(), now);
        }
        let route = scope.thread.as_ref().and_then(crate::notify::route_of);
        let agent = self.runs.meta(&scope.run_id).and_then(|meta| meta.agent);
        let shown = self.runs.notices().asked_by_agent(
            agent.as_deref(),
            title,
            body,
            route,
            self.runs.apps_attached(),
        );
        Ok(json!({ "shown": shown }))
    }

    fn prompt(&self, scope: &Scope, params: &Value) -> Result<Value, Failure> {
        let text = |name: &str| {
            params[name]
                .as_str()
                .map(str::trim)
                .filter(|value| !value.is_empty())
        };
        let space = scope
            .space
            .clone()
            .ok_or_else(|| failure("not_allowed", "this run belongs to no Space"))?;
        if text("space").is_some_and(|named| named != space) {
            return Err(failure(
                "not_allowed",
                "an agent may only start turns in its own Space",
            ));
        }
        let channel = text("channel")
            .ok_or_else(|| failure("bad_request", "say which agent channel"))?
            .to_owned();
        let thread = text("thread").unwrap_or("").to_owned();
        let words = text("text").ok_or_else(|| failure("bad_request", "say what to ask"))?;
        if words.chars().count() > PROMPT_MOST {
            return Err(failure(
                "too_long",
                format!("a prompt is at most {PROMPT_MOST} characters"),
            ));
        }
        if scope.thread.as_ref().is_some_and(|own| {
            own.channel == channel || (!thread.is_empty() && own.thread == thread)
        }) {
            return Err(failure(
                "not_allowed",
                "an agent doesn't write to its own channel",
            ));
        }
        let key = format!("prompt\n{}", scope.run_id);
        {
            let now = Instant::now();
            let mut noticed = self.noticed.lock().unwrap_or_else(PoisonError::into_inner);
            noticed.retain(|_, at| now.saturating_duration_since(*at) < NOTICE_GAP);
            if noticed.contains_key(&key) {
                return Err(failure("too_soon", "one prompt every ten seconds"));
            }
        }
        let agent = self.runs.meta(&scope.run_id).and_then(|meta| meta.agent);
        let sent = self.runs.to_apps(protocol::HostEvent::AgentPrompt {
            run_id: scope.run_id.clone(),
            agent,
            thread: protocol::ThreadRef {
                space,
                channel,
                thread,
            },
            text: words.to_owned(),
        });
        if !sent {
            return Err(failure(
                "not_available",
                "Misty is closed, so the note can't reach the other agent now",
            ));
        }
        self.noticed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, Instant::now());
        Ok(json!({ "forwarded": true }))
    }

    fn output(&self, scope: &Scope, params: &Value) -> Result<Value, Failure> {
        let run_id = params["run_id"]
            .as_str()
            .ok_or_else(|| failure("bad_request", "say which run_id to read"))?
            .to_owned();
        let stream = match params["stream"].as_str().unwrap_or("stdout") {
            "stdout" => protocol::Stream::Stdout,
            "stderr" => protocol::Stream::Stderr,
            _ => return Err(failure("bad_request", "stream is stdout or stderr")),
        };
        let from = params["from"].as_u64().unwrap_or(0);
        let timeout = params["timeout_ms"]
            .as_u64()
            .map(Duration::from_millis)
            .unwrap_or(MOST_WAIT)
            .min(MOST_WAIT);
        self.visible(scope, &run_id).ok_or_else(|| {
            failure(
                "not_found",
                format!("{run_id} isn't an agent of this Space"),
            )
        })?;
        let journal = self
            .runs
            .journal()
            .get(&run_id)
            .ok_or_else(|| failure("not_found", format!("{run_id} has no output")))?;
        let index = match params["process"].as_u64() {
            Some(index) => u32::try_from(index)
                .map_err(|_| failure("bad_request", "that isn't one of the run's processes"))?,
            None => journal
                .meta()
                .processes
                .last()
                .map(|process| process.index)
                .ok_or_else(|| failure("not_found", format!("{run_id} has no output yet")))?,
        };
        if journal.meta().processes.get(index as usize).is_none() {
            return Err(failure(
                "not_found",
                "that isn't one of the run's processes",
            ));
        }
        let mut changes = self.runs.subscribe();
        let read = || -> Result<Option<Value>, Failure> {
            let bytes = journal
                .read_most(index, stream, from, MOST_OUTPUT)
                .ok_or_else(|| {
                    failure(
                        "gone",
                        "that part of the output was dropped; read from later",
                    )
                })?;
            let ended = self
                .visible(scope, &run_id)
                .is_none_or(|state| !matches!(state, RunState::Running | RunState::Waiting));
            if bytes.is_empty() && !ended {
                return Ok(None);
            }
            Ok(Some(json!({
                "run_id": run_id,
                "process": index,
                "from": from,
                "next": from + bytes.len() as u64,
                "text": String::from_utf8_lossy(&bytes),
                "ended": ended && bytes.is_empty(),
                "timed_out": false,
            })))
        };
        if let Some(found) = read()? {
            return Ok(found);
        }
        let waited = self.runtime.block_on(async {
            tokio::time::timeout(timeout, async {
                loop {
                    let grew = journal.grew().notified();
                    tokio::pin!(grew);
                    grew.as_mut().enable();
                    if let Some(found) = read()? {
                        return Ok(found);
                    }
                    tokio::select! {
                        () = &mut grew => {}
                        changed = changes.recv() => {
                            if matches!(changed, Err(tokio::sync::broadcast::error::RecvError::Closed)) {
                                return read()?.ok_or_else(|| failure("gone", "the host is stopping"));
                            }
                        }
                    }
                }
            })
            .await
        });
        match waited {
            Ok(found) => found,
            Err(_) => Ok(json!({
                "run_id": run_id,
                "process": index,
                "from": from,
                "next": from,
                "text": "",
                "ended": false,
                "timed_out": true,
            })),
        }
    }

    fn subscribe(&self, writer: &mut LocalStream, id: Value, scope: &Scope, params: &Value) {
        let mut run_changes = self.runs.subscribe();
        let mut terminal_events = self.terminals.subscribe_events();
        let include_output = params["include_output"].as_bool().unwrap_or(true);
        let filter_terminal = params["terminal_id"].as_str().map(str::to_owned);
        if answer(writer, id, Ok(json!({ "subscribed": true }))).is_err() {
            return;
        }
        let account = scope.account.clone();
        let space = scope.space.clone();
        self.runtime.block_on(async move {
            loop {
                let line_opt = tokio::select! {
                    change = run_changes.recv() => {
                        match change {
                            Ok(change) => {
                                if change.account != account || space.is_none() || change.space != space {
                                    None
                                } else {
                                    Some(json!({
                                        "event": "agent.state",
                                        "run_id": change.run_id,
                                        "state": state_name(change.state),
                                    }))
                                }
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => None,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                        }
                    }
                    term = terminal_events.recv() => {
                        match term {
                            Ok(crate::terminals::TerminalApiEvent::State {
                                id,
                                agent,
                                state,
                                title,
                                custom_label,
                                cwd,
                                resume_command,
                            }) => {
                                if filter_terminal.as_deref().is_some_and(|want| want != id) {
                                    None
                                } else {
                                    Some(json!({
                                        "event": "terminal.state",
                                        "id": id,
                                        "agent": agent,
                                        "state": agent_state_name(state),
                                        "title": title,
                                        "custom_label": custom_label,
                                        "cwd": cwd,
                                        "resume_command": resume_command,
                                    }))
                                }
                            }
                            Ok(crate::terminals::TerminalApiEvent::Output { id, seq, text }) => {
                                if !include_output || filter_terminal.as_deref().is_some_and(|want| want != id) {
                                    None
                                } else {
                                    Some(json!({
                                        "event": "terminal.output",
                                        "id": id,
                                        "seq": seq,
                                        "text": text,
                                    }))
                                }
                            }
                            Ok(crate::terminals::TerminalApiEvent::Closed { id, code }) => {
                                if filter_terminal.as_deref().is_some_and(|want| want != id) {
                                    None
                                } else {
                                    Some(json!({
                                        "event": "terminal.closed",
                                        "id": id,
                                        "code": code,
                                    }))
                                }
                            }
                            Ok(crate::terminals::TerminalApiEvent::Opened { id, folder }) => {
                                if filter_terminal.as_deref().is_some_and(|want| want != id) {
                                    None
                                } else {
                                    Some(json!({
                                        "event": "terminal.opened",
                                        "id": id,
                                        "folder": folder,
                                    }))
                                }
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => None,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                        }
                    }
                };
                if let Some(line) = line_opt {
                    if writeln!(writer, "{line}")
                        .and_then(|()| writer.flush())
                        .is_err()
                    {
                        return;
                    }
                }
            }
        });
    }
}

fn api_schema() -> Value {
    json!({
        "version": crate::server::VERSION,
        "protocol": "json-lines",
        "osc7501": {
            "query": "\\x1b]7501;?\\x07",
            "reply": "\\x1b]7501;v=1\\x07",
            "report": "\\x1b]7501;state=<working|blocked|idle|done|error|clear>[:app=<agent>]\\x07"
        },
        "methods": [
            { "name": "ping", "params": {}, "description": "Check host liveness and version" },
            { "name": "schema", "params": {}, "description": "Describe available RPC methods, events, and OSC 7501 protocol" },
            { "name": "terminal.list", "params": {}, "description": "List open terminals with detected agent, state, custom label, cwd, and resume_command" },
            { "name": "terminal.spawn", "params": { "folder": "string", "id?": "string", "cols?": "u16", "rows?": "u16", "command?": "string" }, "description": "Spawn a new terminal" },
            { "name": "terminal.split", "params": { "id": "string", "direction?": "horizontal|vertical", "command?": "string" }, "description": "Split a terminal in its current working directory" },
            { "name": "terminal.prompt", "params": { "id": "string", "text": "string", "submit?": "bool" }, "description": "Write input/prompt text to a terminal" },
            { "name": "terminal.read", "params": { "id": "string", "lines?": "usize" }, "description": "Read trailing lines from the ghostty-vt scrollback buffer" },
            { "name": "terminal.wait", "params": { "id": "string", "pattern?": "string", "state?": "idle|working|blocked|done", "lines?": "usize", "timeout_ms?": "u64" }, "description": "Wait for output pattern, state predicate, or process exit" },
            { "name": "terminal.resize", "params": { "id": "string", "cols": "u16", "rows": "u16" }, "description": "Resize a terminal PTY and ghostty-vt emulator" },
            { "name": "terminal.close", "params": { "id": "string" }, "description": "Persist and close a terminal" },
            { "name": "terminal.label", "params": { "id": "string", "label?": "string|null" }, "description": "Set or clear a host-synced custom status label" },
            { "name": "terminal.resume", "params": { "id": "string" }, "description": "Run the detected agent resume_command in a terminal" },
            { "name": "status.report", "params": { "id": "string", "state": "idle|working|blocked|done|clear", "agent?": "string" }, "description": "Report agent/program status for a terminal (OSC 7501 equivalent)" },
            { "name": "events.subscribe", "params": { "terminal_id?": "string", "include_output?": "bool" }, "description": "Stream agent.state, terminal.opened, terminal.state, terminal.output, and terminal.closed JSON-line events" },
            { "name": "plugin.list", "params": {}, "description": "List installed terminal plugins" },
            { "name": "plugin.install", "params": { "source": "string", "name?": "string" }, "description": "Install a terminal plugin from a local folder or Git URL" },
            { "name": "plugin.uninstall", "params": { "name": "string" }, "description": "Uninstall a terminal plugin" },
            { "name": "plugin.enable", "params": { "name": "string" }, "description": "Enable a terminal plugin" },
            { "name": "plugin.disable", "params": { "name": "string" }, "description": "Disable a terminal plugin" },
            { "name": "agent.list", "params": {}, "description": "List Space agent runs" },
            { "name": "agent.wait", "params": { "run_id": "string", "until?": "done|waiting|change", "timeout_ms?": "u64" }, "description": "Wait for an agent run state change" },
            { "name": "agent.prompt", "params": { "channel": "string", "text": "string", "thread?": "string" }, "description": "Prompt another agent in the same Space" },
            { "name": "output.wait", "params": { "run_id": "string", "stream?": "stdout|stderr", "from?": "u64", "timeout_ms?": "u64" }, "description": "Stream output from a managed run" },
            { "name": "notification.show", "params": { "title": "string", "body?": "string" }, "description": "Show a desktop notification" },
            { "name": "git.info", "params": { "path": "string" }, "description": "Inspect Git repository and branch status" },
            { "name": "worktree.list", "params": { "repo": "string" }, "description": "List Git worktrees" },
            { "name": "worktree.add", "params": { "repo": "string", "path": "string", "branch?": "string", "new_branch?": "bool", "base?": "string" }, "description": "Add a Git worktree" },
            { "name": "worktree.remove", "params": { "path": "string", "force?": "bool" }, "description": "Remove a Git worktree" }
        ],
        "events": ["agent.state", "terminal.opened", "terminal.state", "terminal.output", "terminal.closed"]
    })
}

fn answer(
    writer: &mut LocalStream,
    id: Value,
    result: Result<Value, Failure>,
) -> std::io::Result<()> {
    let line = match result {
        Ok(result) => json!({ "id": id, "result": result }),
        Err(failure) => json!({
            "id": id,
            "error": { "code": failure.code, "message": failure.message }
        }),
    };
    writeln!(writer, "{line}")?;
    writer.flush()
}

pub const CLI_USAGE: &str = "misty <method> [params as JSON], e.g. misty agent.list, misty agent.wait '{\"run_id\":\"…\"}', misty events.subscribe";

pub fn cli(args: &[std::ffi::OsString]) -> i32 {
    let args: Vec<String> = args
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let Some(method) = args.first().filter(|method| !method.starts_with('-')) else {
        eprintln!("usage: {CLI_USAGE}");
        return 2;
    };
    let params: Value = match args.get(1) {
        Some(raw) => match serde_json::from_str(raw) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("misty: the params aren't JSON: {error}");
                return 2;
            }
        },
        None => json!({}),
    };
    let (Some(socket), Some(token)) = (std::env::var_os(SOCKET_ENV), std::env::var(TOKEN_ENV).ok())
    else {
        eprintln!("misty: this only works inside a run Misty started");
        return 1;
    };
    let mut stream = match ipc::connect_local_stream(Path::new(&socket)) {
        Ok(stream) => stream,
        Err(error) => {
            eprintln!("misty: Misty's host isn't answering: {error}");
            return 1;
        }
    };
    let request = json!({ "id": 1, "token": token, "method": method, "params": params });
    if writeln!(stream, "{request}")
        .and_then(|()| stream.flush())
        .is_err()
    {
        eprintln!("misty: couldn't ask Misty's host");
        return 1;
    }
    let reader = BufReader::new(stream);
    let mut code = 1;
    for line in reader.lines() {
        let Ok(line) = line else { break };
        let value: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        if let Some(error) = value.get("error") {
            eprintln!(
                "misty: {}",
                error["message"].as_str().unwrap_or("the host refused")
            );
            return 1;
        }
        if let Some(result) = value.get("result") {
            println!(
                "{}",
                serde_json::to_string_pretty(result).unwrap_or_default()
            );
            code = 0;
            if method != "events.subscribe" {
                return code;
            }
        } else if value.get("event").is_some() {
            println!("{line}");
        }
    }
    code
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "tests build their repositories in their own temporary folders"
)]
#[path = "api_tests.rs"]
mod tests;
