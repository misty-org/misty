use std::io::{BufRead, BufReader, Read as _, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use protocol::{HostError, Reply, RunState, WorktreeRequest};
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
    pub(crate) fn new(
        runs: Arc<Runs>,
        worktrees: Arc<crate::git::Worktrees>,
        runtime: tokio::runtime::Handle,
    ) -> Arc<Self> {
        Arc::new(Self {
            runs,
            worktrees,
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
                        "that token isn't a run's of this computer",
                    )),
                );
                continue;
            };
            if method == "events.subscribe" {
                self.subscribe(&mut writer, id, &scope);
                return;
            }
            let result = self.call(&scope, &method, &params);
            if answer(&mut writer, id, result).is_err() {
                return;
            }
        }
    }

    fn call(&self, scope: &Scope, method: &str, params: &Value) -> Result<Value, Failure> {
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

    fn subscribe(&self, writer: &mut LocalStream, id: Value, scope: &Scope) {
        let mut changes = self.runs.subscribe();
        if answer(writer, id, Ok(json!({ "subscribed": true }))).is_err() {
            return;
        }
        let account = scope.account.clone();
        let space = scope.space.clone();
        self.runtime.block_on(async move {
            loop {
                let change = match changes.recv().await {
                    Ok(change) => change,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                };
                if change.account != account || space.is_none() || change.space != space {
                    continue;
                }
                let line = json!({
                    "event": "agent.state",
                    "run_id": change.run_id,
                    "state": state_name(change.state),
                });
                if writeln!(writer, "{line}")
                    .and_then(|()| writer.flush())
                    .is_err()
                {
                    return;
                }
            }
        });
    }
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
