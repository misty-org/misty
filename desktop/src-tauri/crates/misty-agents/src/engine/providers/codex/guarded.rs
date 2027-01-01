//! Codex shows the guard every step through a hook that only this run has.
//!
//! Full access keeps its `never`. Asking about everything and saying yes at once would look simpler, but Codex runs a
//! command it was told yes to a second time, outside its sandbox, when the sandbox stops it.

use std::sync::{Arc, Weak};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::oneshot;

use super::args::{native_mode, toml_string, APP_SERVER};
use super::{stop_helper, Shared};
use crate::engine::approvals::RequestKind;
use crate::engine::engine::EngineKind;
use crate::engine::gate::GateVerdict;
use crate::engine::guard::gate::may_skip;
use crate::engine::guard::link::{Answer, Link, LONGEST};
use crate::engine::lock;
use crate::engine::transport::CommandSpec;
use misty_core::clock::now_ms;

const STOPPED: &str = "Nobody could be asked about this step, so it was not run.";

/// Gives Codex the hook. Bots keep the steps Codex may take in a closed list of their own, without hooks.
pub(super) fn open(shared: &Arc<Shared>, spec: &mut CommandSpec) -> Option<Link> {
    if !shared.gate.guards() || shared.bot_lockdown.is_some() {
        return None;
    }
    shared.state(|state| state.watch_steps());
    let weak = Arc::downgrade(shared);
    let opened = Link::open(
        EngineKind::Codex,
        Arc::new(move |step| {
            let shared = weak.clone();
            Box::pin(async move { look(shared, step).await })
        }),
    );
    let Ok(link) = opened else {
        unguarded(shared);
        return None;
    };
    let hooks = format!(
        "hooks={{PreToolUse=[{{matcher=\"*\",hooks=[{{type=\"command\",command={},timeout={LONGEST}}}]}}]}}",
        toml_string(&link.command())
    );
    let at = spec
        .args
        .iter()
        .position(|arg| arg == APP_SERVER)
        .unwrap_or(spec.args.len());
    // A project's own settings can turn hooks off. These count before them.
    let given = ["-c", &hooks, "-c", "features.hooks=true"].map(Into::into);
    spec.args.splice(at..at, given);
    let answers = link.check();
    let shared = Arc::downgrade(shared);
    tokio::spawn(async move {
        if !answers.await {
            if let Some(shared) = shared.upgrade() {
                unguarded(&shared);
            }
        }
    });
    Some(link)
}

/// Tells the person, unless Codex asks about every such step by itself in this mode.
fn unguarded(shared: &Arc<Shared>) {
    let mode = native_mode(&lock(&shared.launch).open.policy);
    if mode.approval == "untrusted" {
        return;
    }
    let outputs = shared.state(|state| state.unguarded(now_ms()));
    shared.emit(outputs);
}

/// The settings a thread opens with. Codex leaves out a hook nobody vouched for, so Misty vouches for its own one, and
/// for no other.
pub(super) async fn trusted(shared: &Arc<Shared>, hook: Option<&str>) -> Value {
    let mut config = shared.thread_config.clone();
    let Some(hook) = hook else {
        return config;
    };
    let folder = lock(&shared.launch).open.folder.clone();
    let listed = shared
        .call(
            "hooks/list",
            json!({ "cwds": [folder] }),
            Some(Duration::from_secs(10)),
        )
        .await
        .unwrap_or_default();
    let own = listed["data"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|folder| folder["hooks"].as_array().into_iter().flatten())
        .find(|listed| listed["source"] == "sessionFlags" && listed["command"] == hook)
        .and_then(|own| Some((own["key"].as_str()?, own["currentHash"].as_str()?)));
    let Some((key, hash)) = own else {
        unguarded(shared);
        return config;
    };
    if !config.is_object() {
        config = json!({});
    }
    config["hooks.state"] = json!({ key: { "enabled": true, "trusted_hash": hash } });
    config
}

/// Takes the question away when Codex stops waiting for it.
struct Waiting {
    shared: Arc<Shared>,
    step: String,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        lock(&self.shared.steps).remove(&self.step);
        let outputs = self
            .shared
            .state(|state| state.step_over(&self.step, now_ms()));
        self.shared.emit(outputs);
    }
}

async fn look(shared: Weak<Shared>, shown: Value) -> Answer {
    let Some(shared) = shared.upgrade() else {
        return Answer::Refuse(STOPPED.into());
    };
    let step = shown["tool_use_id"].as_str().unwrap_or_default().to_owned();
    let tool = shown["tool_name"].as_str().unwrap_or_default();
    let mut input = shown["tool_input"].clone();
    if let Some(input) = input.as_object_mut() {
        input.entry("cwd").or_insert_with(|| shown["cwd"].clone());
    }
    let ask = shared.state(|state| state.step_seen(&step, tool, input.clone()));
    if may_skip(RequestKind::Command, tool, &input) {
        return Answer::GoOn;
    }
    let Some(why) = shared.gate.wall(ask.clone()).await else {
        return Answer::GoOn;
    };
    // What is refused anyway stays refused.
    if let GateVerdict::Deny(why) = shared.gate.decide(ask).await {
        return Answer::Refuse(why);
    }
    let (send, receive) = oneshot::channel();
    lock(&shared.steps).insert(step.clone(), send);
    let waiting = Waiting {
        shared: Arc::clone(&shared),
        step,
    };
    let asked = shared.state(|state| state.hold_step(&waiting.step, &input, why, now_ms()));
    let Some(outputs) = asked else {
        return Answer::Refuse(STOPPED.into());
    };
    shared.emit(outputs);
    match receive.await {
        Ok(None) => Answer::GoOn,
        Ok(Some(why)) => Answer::Refuse(why),
        Err(_) => Answer::Refuse(STOPPED.into()),
    }
}

pub(super) fn answered(shared: &Arc<Shared>, step: &str, no: Option<String>, stop: bool) {
    if let Some(waiting) = lock(&shared.steps).remove(step) {
        let _ = waiting.send(no);
    }
    if !stop {
        return;
    }
    let turn = shared.state(|state| {
        let thread = state.native_thread()?.to_owned();
        Some((thread, state.native_turn()?.to_owned()))
    });
    if let Some((thread, turn)) = turn {
        let shared = Arc::clone(shared);
        tokio::spawn(async move { stop_helper(&shared, thread, turn).await });
    }
}
