use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::sync::{Arc, LazyLock, Mutex};

use engine::adapter::{RequestAnswer, TurnInput};
use engine::approvals::Grant;
use engine::gate::{GateAsk, SharedGate};
use engine::hosted::{Call, FrameSink, HostedSpec};
use engine::output::EngineOutput;
use engine::turn_runner::{SendOutcome, StopOutcome, Wake, Waker};
use engine::{OutputSink, RequestId, TurnId};
use protocol::{ClientMessage, EngineInfo, HostError, HostEvent, Reply, RunNote};
use serde_json::Value;

pub(crate) struct Hooks {
    pub(crate) out: OutputSink,
    pub(crate) gate: SharedGate,
    pub(crate) frames: Option<FrameSink>,
    pub(crate) closed: Arc<dyn Fn() + Send + Sync>,
}

#[derive(Default)]
struct Tracked {
    seq: u64,
    open_turn: Option<TurnId>,
    waiting: HashSet<String>,
    closed: bool,
    attaching: bool,
}

pub(crate) struct Hosted {
    key: String,
    hooks: Hooks,
    waker: Mutex<Option<Waker>>,
    tracked: Mutex<Tracked>,
}

pub(crate) struct Open {
    pub(crate) live_key: String,
    pub(crate) run_id: String,
    pub(crate) body: Option<Value>,
    pub(crate) spec: HostedSpec,
    pub(crate) waker: Option<Waker>,
}

static SESSIONS: LazyLock<Mutex<HashMap<String, Arc<Hosted>>>> = LazyLock::new(Default::default);

fn held<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn hub() -> Result<Arc<protocol::hub::Hub>, String> {
    crate::host::current()
}

fn failed(error: HostError) -> String {
    crate::host::failed(error)
}

pub(crate) fn host_key(live_key: &str, run_id: &str) -> String {
    format!("{live_key}\n{run_id}")
}

pub(crate) fn live_key_of(host_key: &str) -> &str {
    host_key
        .rsplit_once('\n')
        .map_or(host_key, |(live, _)| live)
}

fn text(value: &OsString) -> Option<String> {
    value.to_str().map(str::to_owned)
}

pub(crate) fn run_env(own: &[(OsString, OsString)], path: OsString) -> Vec<(String, String)> {
    build_run_env(std::env::vars_os(), own, path)
}

pub(crate) fn build_run_env(
    inherited: impl IntoIterator<Item = (OsString, OsString)>,
    own: &[(OsString, OsString)],
    path: OsString,
) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = inherited
        .into_iter()
        .filter_map(|(key, value)| {
            let key = key.into_string().ok()?;
            if crate::host::process::is_blocked_inherited_env(&key) {
                return None;
            }
            Some((key, value.into_string().ok()?))
        })
        .collect();
    let mut set = |key: String, value: String| {
        env.retain(|(have, _)| have != &key);
        env.push((key, value));
    };
    for (key, value) in own {
        if let (Some(key), Some(value)) = (text(key), text(value)) {
            set(key, value);
        }
    }
    if let Some(path) = text(&path) {
        set("PATH".into(), path);
    }
    env
}

fn parse<T: serde::de::DeserializeOwned>(reply: Result<Reply, HostError>) -> Result<T, String> {
    match reply.map_err(failed)? {
        Reply::Engine(raw) => serde_json::from_str(&raw).map_err(|error| error.to_string()),
        other => Err(format!("the host answered with {other:?}")),
    }
}

impl Hosted {
    fn new(key: String, hooks: Hooks, waker: Option<Waker>) -> Arc<Self> {
        Arc::new(Self {
            key,
            hooks,
            waker: Mutex::new(waker),
            tracked: Mutex::new(Tracked::default()),
        })
    }

    pub(crate) fn open_turn(&self) -> Option<TurnId> {
        held(&self.tracked).open_turn.clone()
    }

    pub(crate) fn has_request(&self, request: &RequestId) -> bool {
        held(&self.tracked).waiting.contains(request.as_str())
    }

    pub(crate) async fn send(
        &self,
        input: TurnInput,
        client_message_id: &str,
        skills: Vec<(String, String)>,
    ) -> Result<SendOutcome, String> {
        let turn = input.turn.clone();
        let run_id = if input.intent == engine::items::InputIntent::TurnStart {
            client_message_id.to_owned()
        } else {
            String::new()
        };
        let raw = serde_json::to_string(&input).map_err(|error| error.to_string())?;
        let reply = hub()?
            .request(ClientMessage::EngineSend {
                session: self.key.clone(),
                run_id,
                input: raw,
                client_message_id: client_message_id.to_owned(),
                skills,
            })
            .await;
        let outcome: SendOutcome = parse(reply)?;
        if outcome == SendOutcome::Started {
            held(&self.tracked).open_turn = Some(turn);
        }
        Ok(outcome)
    }

    pub(crate) async fn stop(&self, by: &str) -> StopOutcome {
        self.stop_with(by, false).await
    }

    pub(crate) async fn force_stop(&self, by: &str) -> StopOutcome {
        self.stop_with(by, true).await
    }

    async fn stop_with(&self, by: &str, force: bool) -> StopOutcome {
        let Ok(hub) = hub() else {
            return StopOutcome::NothingRunning;
        };
        let reply = hub
            .request(ClientMessage::EngineStop {
                session: self.key.clone(),
                by: by.to_owned(),
                force,
            })
            .await;
        parse(reply).unwrap_or(StopOutcome::NothingRunning)
    }

    pub(crate) async fn answer_by(
        &self,
        request: RequestId,
        answer: RequestAnswer,
        by: &str,
    ) -> Result<(), String> {
        let raw = serde_json::to_string(&answer).map_err(|error| error.to_string())?;
        hub()?
            .request(ClientMessage::EngineAnswer {
                session: self.key.clone(),
                request: request.as_str().to_owned(),
                answer: raw,
                by: by.to_owned(),
            })
            .await
            .map(|_| ())
            .map_err(|error| match error {
                HostError::Failed(why) => why,
                other => failed(other),
            })
    }

    pub(crate) async fn call(&self, call: Call) -> Result<Value, String> {
        let raw = serde_json::to_string(&call).map_err(|error| error.to_string())?;
        let reply = hub()?
            .request(ClientMessage::EngineCall {
                session: self.key.clone(),
                call: raw,
            })
            .await;
        parse(reply)
    }

    pub(crate) async fn background(&self) -> u32 {
        self.call(Call::Background)
            .await
            .ok()
            .and_then(|value| value.as_u64())
            .map_or(0, |count| u32::try_from(count).unwrap_or(u32::MAX))
    }

    pub(crate) async fn running(&self) -> bool {
        self.call(Call::Running)
            .await
            .ok()
            .and_then(|value| value.as_bool())
            == Some(true)
    }

    pub(crate) fn set_waker(&self, waker: Option<Waker>) {
        let wake = waker.is_some();
        *held(&self.waker) = waker;
        let key = self.key.clone();
        if let Ok(hub) = hub() {
            tauri::async_runtime::spawn(async move {
                let _ = hub
                    .request(ClientMessage::EngineWaker { session: key, wake })
                    .await;
            });
        }
    }

    pub(crate) async fn close(&self) {
        let first = {
            let mut tracked = held(&self.tracked);
            !std::mem::replace(&mut tracked.closed, true)
        };
        forget(&self.key);
        if first {
            if let Ok(hub) = hub() {
                let _ = hub
                    .request(ClientMessage::EngineClose {
                        session: self.key.clone(),
                    })
                    .await;
            }
        }
    }

    fn track(&self, output: &EngineOutput) {
        let mut tracked = held(&self.tracked);
        match output {
            EngineOutput::TurnUpdated(record) if !record.status.is_terminal() => {
                tracked.open_turn = Some(record.turn_id.clone());
            }
            EngineOutput::Terminal(terminal) => {
                if tracked.open_turn.as_ref() == Some(&terminal.turn_id) {
                    tracked.open_turn = None;
                }
                tracked.waiting.clear();
            }
            EngineOutput::ItemUpserted(item) => {
                if let Some(request) = item.body.request_id() {
                    if item.status.is_terminal() {
                        tracked.waiting.remove(request.as_str());
                    } else {
                        tracked.waiting.insert(request.as_str().to_owned());
                    }
                }
            }
            _ => {}
        }
    }

    fn deliver(self: &Arc<Self>, seq: u64, raw: &str) {
        let gap = {
            let mut tracked = held(&self.tracked);
            if tracked.closed || seq <= tracked.seq {
                return;
            }
            if seq > tracked.seq + 1 && !tracked.attaching {
                Some(tracked.seq)
            } else {
                tracked.seq = seq;
                None
            }
        };
        if let Some(since) = gap {
            reattach(Arc::clone(self), since);
            return;
        }
        let Ok(output) = serde_json::from_str::<EngineOutput>(raw) else {
            return;
        };
        self.track(&output);
        (self.hooks.out)(output);
    }

    fn ended(&self) {
        let first = {
            let mut tracked = held(&self.tracked);
            !std::mem::replace(&mut tracked.closed, true)
        };
        forget(&self.key);
        if first {
            (self.hooks.closed)();
        }
    }
}

fn forget(key: &str) {
    held(&SESSIONS).remove(key);
}

fn session(key: &str) -> Option<Arc<Hosted>> {
    held(&SESSIONS).get(key).cloned()
}

pub(crate) async fn open(open: Open, hooks: Hooks) -> Result<Arc<Hosted>, String> {
    let hub = hub()?;
    let key = host_key(&open.live_key, &open.run_id);
    let (account, thread) = open
        .body
        .as_ref()
        .map(crate::host::process::place_of)
        .unwrap_or_default();
    let grants = crate::host::process::run_grants(&open.run_id, open.body.as_ref());
    let spec = serde_json::to_string(&open.spec).map_err(|error| error.to_string())?;
    let hosted = Hosted::new(key.clone(), hooks, open.waker.clone());
    held(&SESSIONS).insert(key.clone(), Arc::clone(&hosted));
    let opened = hub
        .request(ClientMessage::EngineOpen {
            session: key.clone(),
            run_id: open.run_id.clone(),
            account,
            thread,
            spec,
            grants,
            wake: open.waker.is_some(),
        })
        .await;
    if let Err(error) = opened {
        forget(&key);
        return Err(failed(error));
    }
    let mut notes = open
        .body
        .as_ref()
        .map(crate::host::process::notes_of)
        .unwrap_or_default();
    notes.extend(
        super::mcp::tokens_of(&open.run_id)
            .into_iter()
            .map(RunNote::McpToken),
    );
    for note in notes {
        let _ = hub
            .request(ClientMessage::RunNote {
                run_id: open.run_id.clone(),
                note,
            })
            .await;
    }
    Ok(hosted)
}

pub(crate) fn adopt(info: &EngineInfo, hooks: Hooks) -> Arc<Hosted> {
    let hosted = Hosted::new(info.session.clone(), hooks, None);
    {
        let mut tracked = held(&hosted.tracked);
        tracked.open_turn = info.open_turn.as_deref().map(TurnId::from);
        tracked.waiting = info.waiting.iter().cloned().collect();
        tracked.seq = info.turn_from;
    }
    held(&SESSIONS).insert(info.session.clone(), Arc::clone(&hosted));
    hosted
}

pub(crate) fn follow(hosted: &Arc<Hosted>) {
    let since = held(&hosted.tracked).seq;
    reattach(Arc::clone(hosted), since);
}

fn reattach(hosted: Arc<Hosted>, since: u64) {
    {
        let mut tracked = held(&hosted.tracked);
        if tracked.attaching || tracked.closed {
            return;
        }
        tracked.attaching = true;
    }
    tauri::async_runtime::spawn(async move {
        let answer = match hub() {
            Ok(hub) => {
                hub.request(ClientMessage::EngineAttach {
                    session: hosted.key.clone(),
                    since,
                })
                .await
            }
            Err(_) => Err(HostError::Gone),
        };
        held(&hosted.tracked).attaching = false;
        if let Err(HostError::NotFound(_)) = answer {
            hosted.ended();
        }
    });
}

pub(crate) fn reattach_all() {
    let sessions: Vec<Arc<Hosted>> = held(&SESSIONS).values().cloned().collect();
    for hosted in sessions {
        let since = held(&hosted.tracked).seq;
        reattach(hosted, since);
    }
}

fn answer_gate(hosted: Arc<Hosted>, ask: u64, raw: String) {
    tauri::async_runtime::spawn(async move {
        let verdict = match serde_json::from_str::<GateAsk>(&raw) {
            Ok(ask) => hosted.hooks.gate.decide(ask).await,
            Err(_) => engine::gate::GateVerdict::Ask,
        };
        let Ok(verdict) = serde_json::to_string(&verdict) else {
            return;
        };
        if let Ok(hub) = hub() {
            let _ = hub
                .request(ClientMessage::EngineVerdict {
                    session: hosted.key.clone(),
                    ask,
                    verdict,
                })
                .await;
        }
    });
}

pub(crate) fn route(event: &HostEvent) -> bool {
    match event {
        HostEvent::EngineOutput {
            session: key,
            seq,
            output,
        } => {
            if let Some(hosted) = session(key) {
                hosted.deliver(*seq, output);
            }
        }
        HostEvent::EngineGate {
            session: key,
            ask,
            gate,
        } => match session(key) {
            Some(hosted) => answer_gate(hosted, *ask, gate.clone()),
            None => {
                let (key, ask) = (key.clone(), *ask);
                tauri::async_runtime::spawn(async move {
                    if let Ok(hub) = hub() {
                        let _ = hub
                            .request(ClientMessage::EngineVerdict {
                                session: key,
                                ask,
                                verdict: r#"{"verdict":"ask"}"#.into(),
                            })
                            .await;
                    }
                });
            }
        },
        HostEvent::EngineGranted {
            session: key,
            grant,
        } => {
            if let (Some(hosted), Ok(grant)) = (session(key), serde_json::from_str::<Grant>(grant))
            {
                hosted.hooks.gate.granted(grant);
            }
        }
        HostEvent::EngineFrame {
            session: key,
            frame,
        } => {
            if let (Some(hosted), Ok(frame)) = (session(key), serde_json::from_str::<Value>(frame))
            {
                if let Some(frames) = hosted.hooks.frames.as_ref() {
                    frames(&frame);
                }
            }
        }
        HostEvent::EngineWake { session: key, wake } => {
            if let (Some(hosted), Ok(wake)) = (session(key), serde_json::from_str::<Wake>(wake)) {
                let waker = held(&hosted.waker).clone();
                if let Some(waker) = waker {
                    waker(wake);
                }
            }
        }
        HostEvent::EngineClosed { session: key } => {
            if let Some(hosted) = session(key) {
                hosted.ended();
            }
        }
        _ => return false,
    }
    true
}

pub(crate) fn body_of(info: &EngineInfo) -> Option<Value> {
    serde_json::from_str(info.request.as_deref()?).ok()
}

pub(crate) fn known(key: &str) -> bool {
    held(&SESSIONS).contains_key(key)
}

#[cfg(test)]
#[path = "hosted_tests.rs"]
mod tests;
