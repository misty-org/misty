use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine::acp::{AcpAdapter, AcpSession};
use crate::engine::adapter::{
    EngineSession, NativeSession, OpenSession, RequestAnswer, RuntimePolicy, Selection, TurnInput,
};
use crate::engine::bot_lockdown::BotLockdownConfig;
use crate::engine::claude::{ClaudeAdapter, ClaudeSession};
use crate::engine::codex::{CodexAdapter, CodexSession};
use crate::engine::engine::EngineKind;
use crate::engine::gate::SharedGate;
use crate::engine::ids::{RequestId, ThreadId, TurnId};
use crate::engine::jsonl::{JsonlAdapter, JsonlProtocol, JsonlSession};
use crate::engine::output::OutputSink;
use crate::engine::transport::Spawner;
use crate::engine::turn_runner::{
    Caps, RunnerConfig, RunnerCore, SendOutcome, StopOutcome, TurnRunner, Waker,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireProtocol {
    #[default]
    Auto,
    Acp,
    StreamJson,
    PiRpc,
    GenericJsonl,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostedSpec {
    pub engine: EngineKind,
    pub thread: ThreadId,
    pub folder: PathBuf,
    #[serde(default)]
    pub extra_dirs: Vec<PathBuf>,
    pub binary: PathBuf,
    #[serde(default)]
    pub env: Vec<(String, String)>,
    #[serde(default)]
    pub resume: Option<NativeSession>,
    #[serde(default)]
    pub selection: Selection,
    pub policy: RuntimePolicy,
    #[serde(default)]
    pub mcp: Value,
    #[serde(default)]
    pub system: Option<String>,
    #[serde(default)]
    pub budget_usd: Option<f64>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub reported_modes: Vec<String>,
    #[serde(default)]
    pub thread_config: Value,
    #[serde(default)]
    pub writable: Vec<PathBuf>,
    #[serde(default)]
    pub observe: Vec<String>,
    #[serde(default)]
    pub caps: Caps,
    #[serde(default)]
    pub interrupt_timeout_ms: Option<u64>,
}

impl HostedSpec {
    pub fn open_session(&self) -> OpenSession {
        OpenSession {
            thread: self.thread.clone(),
            folder: self.folder.clone(),
            extra_dirs: self.extra_dirs.clone(),
            binary: self.binary.clone(),
            env: self
                .env
                .iter()
                .map(|(key, value)| (OsString::from(key), OsString::from(value)))
                .collect(),
            resume: self.resume.clone(),
            selection: self.selection.clone(),
            policy: self.policy.clone(),
            mcp: self.mcp.clone(),
            system: self.system.clone(),
            budget_usd: self.budget_usd,
            args: self.args.iter().map(OsString::from).collect(),
        }
    }

    pub fn runner_config(&self) -> RunnerConfig {
        let mut config = RunnerConfig::new(self.thread.clone(), self.engine);
        config.caps = self.caps;
        config.same_owner_control = self.thread_config["same_owner_control"] == true
            || BotLockdownConfig::from_thread_config(&self.thread_config).is_some();
        config
    }

    fn interrupt_timeout(&self) -> Option<Duration> {
        self.interrupt_timeout_ms.map(Duration::from_millis)
    }

    pub fn wire_protocol(&self) -> WireProtocol {
        // Never bypass Gemini's supervised ACP handshake via a thread protocol hint.
        if self.engine == EngineKind::GEMINI {
            return WireProtocol::Acp;
        }
        // Pi speaks only its own protocol.
        if self.engine == EngineKind::PI {
            return WireProtocol::PiRpc;
        }
        match self.thread_config["protocol"].as_str() {
            Some("acp") => WireProtocol::Acp,
            Some("stream_json") | Some("stream-json") => WireProtocol::StreamJson,
            Some("pi_rpc") | Some("pi-rpc") => WireProtocol::PiRpc,
            Some("generic_jsonl") | Some("generic-jsonl") | Some("jsonl") => {
                WireProtocol::GenericJsonl
            }
            _ => WireProtocol::Auto,
        }
    }

    pub fn resolved_jsonl_protocol(&self) -> Option<JsonlProtocol> {
        match self.wire_protocol() {
            WireProtocol::StreamJson => Some(JsonlProtocol::StreamJson),
            WireProtocol::PiRpc => Some(JsonlProtocol::PiRpc),
            WireProtocol::GenericJsonl => Some(JsonlProtocol::GenericJsonl),
            WireProtocol::Acp => None,
            WireProtocol::Auto => {
                let has_stream_json = self
                    .args
                    .windows(2)
                    .any(|w| w[0] == "--output-format" && w[1] == "stream-json")
                    || self.args.iter().any(|a| a == "--output-format=stream-json");
                if has_stream_json {
                    return Some(JsonlProtocol::StreamJson);
                }
                let has_pi_rpc = self
                    .args
                    .windows(2)
                    .any(|w| w[0] == "--mode" && w[1] == "rpc")
                    || self.args.iter().any(|a| a == "--mode=rpc");
                if has_pi_rpc {
                    return Some(JsonlProtocol::PiRpc);
                }
                None
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "call",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Call {
    ContextUsage,
    StopTask { task: String },
    Running,
    Background,
}

pub fn frame_keys(frame: &Value) -> Vec<String> {
    let mut keys = Vec::new();
    if let Some(kind) = frame["type"].as_str() {
        keys.push(kind.to_owned());
        if let Some(subtype) = frame["subtype"].as_str() {
            keys.push(format!("{kind}/{subtype}"));
        }
    }
    if let Some(method) = frame["method"].as_str() {
        keys.push(method.to_owned());
        let params = &frame["params"];
        let update = params.get("update").unwrap_or(params);
        if let Some(kind) = update["sessionUpdate"].as_str() {
            keys.push(format!("{method}:{kind}"));
        }
    }
    keys
}

pub fn observes(wanted: &[String], frame: &Value) -> bool {
    !wanted.is_empty()
        && frame_keys(frame)
            .iter()
            .any(|key| wanted.iter().any(|want| want == key))
}

pub fn skills_wanted(text: &str) -> Vec<&str> {
    text.split(char::is_whitespace)
        .filter_map(|word| word.strip_prefix('$'))
        .map(|word| word.trim_end_matches([',', '.', ';', ')', '!', '?']))
        .filter(|word| !word.is_empty())
        .collect()
}

pub type FrameSink = Arc<dyn Fn(&Value) + Send + Sync>;

pub struct Hooks {
    pub spawner: Arc<dyn Spawner>,
    pub gate: SharedGate,
    pub frames: Option<FrameSink>,
    pub out: OutputSink,
    pub waker: Option<Waker>,
}

pub trait Driver: Send + Sync {
    fn send(
        &self,
        input: TurnInput,
        client_message_id: String,
    ) -> BoxFuture<'static, Result<SendOutcome, String>>;
    fn stop(&self, by: String, escalate: bool) -> BoxFuture<'static, StopOutcome>;
    fn force_stop(&self, by: String) -> BoxFuture<'static, StopOutcome>;
    fn answer(
        &self,
        request: RequestId,
        answer: RequestAnswer,
        by: String,
    ) -> BoxFuture<'static, Result<(), String>>;
    fn call(&self, call: Call) -> BoxFuture<'static, Result<Value, String>>;
    fn close(&self) -> BoxFuture<'static, ()>;
    fn open_turn(&self) -> Option<TurnId>;
    fn native_session(&self) -> Option<String>;
    fn set_skills(&self, skills: Vec<(String, String)>);
    fn set_waker(&self, waker: Option<Waker>);
    fn core(&self) -> Arc<RunnerCore>;
}

trait Session: EngineSession + Clone + Sync + 'static {
    fn open_turn(&self) -> Option<TurnId>;
    fn native_session(&self) -> Option<String>;
    fn answer_by(
        &self,
        request: RequestId,
        answer: RequestAnswer,
        by: String,
    ) -> BoxFuture<'static, Result<(), String>>;
    fn call(&self, call: Call) -> BoxFuture<'static, Result<Value, String>>;
}

impl Session for ClaudeSession {
    fn open_turn(&self) -> Option<TurnId> {
        ClaudeSession::open_turn(self)
    }

    fn native_session(&self) -> Option<String> {
        ClaudeSession::native_session(self)
    }

    fn answer_by(
        &self,
        request: RequestId,
        answer: RequestAnswer,
        by: String,
    ) -> BoxFuture<'static, Result<(), String>> {
        let session = self.clone();
        Box::pin(async move {
            session
                .answer_by(request, answer, &by)
                .await
                .map_err(|error| error.to_string())
        })
    }

    fn call(&self, call: Call) -> BoxFuture<'static, Result<Value, String>> {
        let session = self.clone();
        Box::pin(async move {
            match call {
                Call::ContextUsage => Ok(session.context_usage().await.unwrap_or(Value::Null)),
                Call::StopTask { task } => session.stop_task(&task).await.map(|()| Value::Null),
                Call::Running => Ok(Value::Bool(session.running().await)),
                Call::Background => Ok(Value::from(session.background_pending())),
            }
        })
    }
}

impl Session for CodexSession {
    fn open_turn(&self) -> Option<TurnId> {
        CodexSession::open_turn(self)
    }

    fn native_session(&self) -> Option<String> {
        CodexSession::native_session(self)
    }

    fn answer_by(
        &self,
        request: RequestId,
        answer: RequestAnswer,
        by: String,
    ) -> BoxFuture<'static, Result<(), String>> {
        let session = self.clone();
        Box::pin(async move {
            session
                .answer_by(request, answer, &by)
                .await
                .map_err(|error| error.to_string())
        })
    }

    fn call(&self, call: Call) -> BoxFuture<'static, Result<Value, String>> {
        let session = self.clone();
        Box::pin(async move {
            generic_call(call, session.running().await, session.background_pending())
        })
    }
}

impl Session for AcpSession {
    fn open_turn(&self) -> Option<TurnId> {
        AcpSession::open_turn(self)
    }

    fn native_session(&self) -> Option<String> {
        AcpSession::native_session(self)
    }

    fn answer_by(
        &self,
        request: RequestId,
        answer: RequestAnswer,
        by: String,
    ) -> BoxFuture<'static, Result<(), String>> {
        let session = self.clone();
        Box::pin(async move {
            session
                .answer_by(request, answer, &by)
                .await
                .map_err(|error| error.to_string())
        })
    }

    fn call(&self, call: Call) -> BoxFuture<'static, Result<Value, String>> {
        let session = self.clone();
        Box::pin(async move {
            generic_call(call, session.running().await, session.background_pending())
        })
    }
}

impl Session for JsonlSession {
    fn open_turn(&self) -> Option<TurnId> {
        JsonlSession::open_turn(self)
    }

    fn native_session(&self) -> Option<String> {
        JsonlSession::native_session(self)
    }

    fn answer_by(
        &self,
        request: RequestId,
        _answer: RequestAnswer,
        _by: String,
    ) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async move { Err(format!("Nothing is waiting for an answer as {request}.")) })
    }

    fn call(&self, call: Call) -> BoxFuture<'static, Result<Value, String>> {
        let session = self.clone();
        Box::pin(async move {
            generic_call(call, session.running().await, session.background_pending())
        })
    }
}

fn generic_call(call: Call, running: bool, background: u32) -> Result<Value, String> {
    match call {
        Call::ContextUsage => Ok(Value::Null),
        Call::StopTask { .. } => Err("This engine can't stop a background task.".into()),
        Call::Running => Ok(Value::Bool(running)),
        Call::Background => Ok(Value::from(background)),
    }
}

struct Hosted<S> {
    runner: TurnRunner<S>,
    skills: Arc<Mutex<Vec<(String, String)>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl<S: Session> Driver for Hosted<S> {
    fn send(
        &self,
        input: TurnInput,
        client_message_id: String,
    ) -> BoxFuture<'static, Result<SendOutcome, String>> {
        let runner = self.runner.clone();
        Box::pin(async move {
            runner
                .send(input, &client_message_id)
                .await
                .map_err(|error| error.to_string())
        })
    }

    fn stop(&self, by: String, escalate: bool) -> BoxFuture<'static, StopOutcome> {
        let runner = self.runner.clone();
        Box::pin(async move { runner.stop_with_escalation(&by, escalate).await })
    }

    fn force_stop(&self, by: String) -> BoxFuture<'static, StopOutcome> {
        let runner = self.runner.clone();
        Box::pin(async move { runner.force_stop(&by).await })
    }

    fn answer(
        &self,
        request: RequestId,
        answer: RequestAnswer,
        by: String,
    ) -> BoxFuture<'static, Result<(), String>> {
        self.runner.session().answer_by(request, answer, by)
    }

    fn call(&self, call: Call) -> BoxFuture<'static, Result<Value, String>> {
        self.runner.session().call(call)
    }

    fn close(&self) -> BoxFuture<'static, ()> {
        let runner = self.runner.clone();
        Box::pin(async move { runner.close().await })
    }

    fn open_turn(&self) -> Option<TurnId> {
        self.runner.session().open_turn()
    }

    fn native_session(&self) -> Option<String> {
        self.runner.session().native_session()
    }

    fn set_skills(&self, skills: Vec<(String, String)>) {
        *lock(&self.skills) = skills;
    }

    fn set_waker(&self, waker: Option<Waker>) {
        self.runner.core().set_waker(waker);
    }

    fn core(&self) -> Arc<RunnerCore> {
        Arc::clone(self.runner.core())
    }
}

fn observer_of(spec: &HostedSpec, frames: Option<FrameSink>) -> Option<FrameSink> {
    let frames = frames?;
    if spec.observe.is_empty() {
        return None;
    }
    let wanted = spec.observe.clone();
    Some(Arc::new(move |frame: &Value| {
        if observes(&wanted, frame) {
            frames(frame);
        }
    }))
}

pub fn open(spec: &HostedSpec, hooks: Hooks) -> Arc<dyn Driver> {
    let Hooks {
        spawner,
        gate,
        frames,
        out,
        waker,
    } = hooks;
    let gate = crate::engine::memory_folder::gate(gate, &spec.extra_dirs);
    let core = RunnerCore::new(spec.runner_config(), out);
    core.set_waker(waker);
    let observer = observer_of(spec, frames);
    let skills: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
    let open = spec.open_session();
    let lockdown = BotLockdownConfig::from_thread_config(&spec.thread_config);
    match spec.engine {
        EngineKind::Claude => {
            let mut adapter =
                ClaudeAdapter::new(spawner, gate).with_reported_modes(spec.reported_modes.clone());
            if let Some(lockdown) = lockdown {
                adapter = adapter.with_bot_lockdown(lockdown);
            }
            if let Some(observer) = observer {
                adapter = adapter.with_observer(observer);
            }
            if let Some(timeout) = spec.interrupt_timeout() {
                adapter = adapter.with_interrupt_timeout(timeout);
            }
            let session = adapter.open(open, core.sink());
            Arc::new(Hosted {
                runner: TurnRunner::new(core, session),
                skills,
            })
        }
        EngineKind::Codex => {
            let kept = Arc::clone(&skills);
            let mut adapter = CodexAdapter::new(spawner, gate)
                .with_thread_config(spec.thread_config.clone())
                .with_skills(Arc::new(move |text: &str| {
                    let wanted = skills_wanted(text);
                    lock(&kept)
                        .iter()
                        .filter(|(name, _)| wanted.contains(&name.as_str()))
                        .cloned()
                        .collect()
                }));
            if let Some(lockdown) = lockdown {
                adapter = adapter.with_bot_lockdown(lockdown);
            }
            if let Some(observer) = observer {
                adapter = adapter.with_observer(observer);
            }
            if let Some(timeout) = spec.interrupt_timeout() {
                adapter = adapter.with_interrupt_timeout(timeout);
            }
            let session = adapter.open(open, core.sink());
            Arc::new(Hosted {
                runner: TurnRunner::new(core, session),
                skills,
            })
        }
        EngineKind::Acp(flavor) => {
            if let Some(jsonl_protocol) = spec.resolved_jsonl_protocol() {
                let mut adapter = JsonlAdapter::new(spec.engine, jsonl_protocol, spawner)
                    .with_gate(gate, spec.writable.clone());
                if let Some(observer) = observer {
                    adapter = adapter.with_observer(observer);
                }
                if let Some(timeout) = spec.interrupt_timeout() {
                    adapter = adapter.with_interrupt_timeout(timeout);
                }
                let session = adapter.open(open, core.sink());
                return Arc::new(Hosted {
                    runner: TurnRunner::new(core, session),
                    skills,
                });
            }
            let mut adapter =
                AcpAdapter::new(flavor, spawner, gate).with_writable(spec.writable.clone());
            if let Some(observer) = observer {
                adapter = adapter.with_observer(observer);
            }
            if let Some(timeout) = spec.interrupt_timeout() {
                adapter = adapter.with_interrupt_timeout(timeout);
            }
            let session = adapter.open(open, core.sink());
            Arc::new(Hosted {
                runner: TurnRunner::new(core, session),
                skills,
            })
        }
    }
}

#[cfg(test)]
#[path = "hosted_tests.rs"]
mod tests;
