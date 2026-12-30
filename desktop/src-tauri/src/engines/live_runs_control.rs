//! Live-session inspection, rollback, and native fork helpers for `live_runs`.

use misty_agents::engine::adapter::{
    ForkInput, NativeSession, RollbackTarget, RuntimePolicy, Snapshot,
};
use misty_agents::engine::gate::{GateAsk, GateVerdict};
use misty_agents::engine::hosted::Call;
use misty_agents::engine::modes::MistyMode;
use misty_agents::engine::EngineKind;
use serde_json::Value;

use crate::agents::run_control::tool_policy::RunFacts;

use super::{close, held, LIVE};

fn runtime_store() -> Option<misty_core::storage::store::Store> {
    super::super::runs::app().and_then(|app| {
        tauri::Manager::try_state::<crate::app::runtime::MistyRuntime>(&app)
            .map(|r| r.environment.store())
    })
}

pub(crate) fn disabled_mcp_denial(kind: EngineKind, ask: &GateAsk) -> Option<String> {
    let db = runtime_store()?;
    let hint = ask
        .input
        .pointer("/_meta/serverName")
        .or_else(|| ask.input.pointer("/_meta/mcpServer"))
        .and_then(Value::as_str);
    super::super::mcp_manage::check_disabled_mcp_tool(&db, kind.id(), &ask.tool, hint)
}

pub(crate) async fn evaluate_auto_gate(
    facts: &RunFacts,
    folder: &str,
    kind: EngineKind,
    ask: &GateAsk,
    touches: super::super::gate_policy::Touches,
) -> GateVerdict {
    let Some(db) = runtime_store() else {
        return GateVerdict::Ask;
    };
    let paths = match touches {
        super::super::gate_policy::Touches::Paths(p) => p,
        super::super::gate_policy::Touches::Unknown => Vec::new(),
    };
    crate::agents::run_control::auto_judge::evaluate_engine_gate(
        &db,
        facts,
        folder,
        kind.id(),
        ask,
        paths,
    )
    .await
}

pub(crate) fn policy_for_launch(
    kind: EngineKind,
    permission: &str,
    sandboxed: bool,
    account: &str,
) -> RuntimePolicy {
    let mut mode = super::mode_of(permission);
    if kind == EngineKind::Claude && mode == MistyMode::Auto {
        let use_own = runtime_store().is_some_and(|db| {
            crate::agents::run_control::auto_judge::claude_uses_own_classifier(&db, account)
        });
        if !use_own {
            // Launch Claude in supervised/asking mode so file writes & commands route through
            // MistyGate -> auto_judge::evaluate instead of bypassing guardrails via acceptEdits.
            mode = MistyMode::Supervised;
        }
    }
    RuntimePolicy::of(mode, sandboxed)
}

pub(crate) fn auto_policy_fingerprint(account: &str) -> Value {
    let Some(db) = runtime_store() else {
        return Value::Null;
    };
    let (config, _) =
        crate::agents::run_control::auto_policy::load_config_and_personal(&db, account);
    serde_json::to_value(config).unwrap_or(Value::Null)
}

pub(crate) async fn context_usage(account: &str, conversation: &str) -> Option<Value> {
    let live = held(&LIVE)
        .values()
        .find(|live| {
            live.kind == EngineKind::Claude
                && live.account == account
                && live.conversation == conversation
        })
        .cloned()?;
    live.hosted
        .call(Call::ContextUsage)
        .await
        .ok()
        .filter(|usage| !usage.is_null())
}

pub(crate) fn native_session_of(account: &str, conversation: &str, engine: &str) -> Option<String> {
    let live = held(&LIVE)
        .values()
        .find(|live| {
            live.account == account && live.conversation == conversation && live.kind.id() == engine
        })
        .cloned()?;
    let result = held(&live.inner)
        .session_id
        .clone()
        .filter(|id| !id.is_empty());
    result
}

pub(crate) fn has_live_turn(account: &str, conversation: &str) -> bool {
    held(&LIVE).values().any(|live| {
        live.account == account
            && live.conversation == conversation
            && live.hosted.open_turn().is_some()
    })
}

pub(crate) async fn rollback(
    account: &str,
    conversation: &str,
    target: RollbackTarget,
) -> Option<Result<Snapshot, String>> {
    let live = held(&LIVE)
        .values()
        .find(|live| live.account == account && live.conversation == conversation)
        .cloned()?;
    if live.hosted.open_turn().is_some() {
        return Some(Err(
            "Wait for the current turn to finish before undoing.".into()
        ));
    }
    match live.hosted.call(Call::Rollback { target }).await {
        Ok(value) => match serde_json::from_value::<Snapshot>(value) {
            Ok(snapshot) => {
                {
                    let mut inner = held(&live.inner);
                    inner.session_id = snapshot
                        .native
                        .as_ref()
                        .map(|native| native.session_id.clone());
                }
                if snapshot.native.is_none() {
                    close(live);
                }
                Some(Ok(snapshot))
            }
            Err(error) => Some(Err(format!(
                "Misty couldn't read the rollback result: {error}"
            ))),
        },
        Err(error) => Some(Err(error)),
    }
}

pub(crate) async fn fork(
    account: &str,
    conversation: &str,
    engine: &str,
    input: ForkInput,
) -> Option<Result<NativeSession, String>> {
    let live = held(&LIVE)
        .values()
        .find(|live| {
            live.account == account && live.conversation == conversation && live.kind.id() == engine
        })
        .cloned()?;
    match live.hosted.call(Call::Fork { input }).await {
        Ok(value) => match serde_json::from_value::<NativeSession>(value) {
            Ok(native) => Some(Ok(native)),
            Err(error) => Some(Err(format!("Misty couldn't read the fork result: {error}"))),
        },
        Err(error) => Some(Err(error)),
    }
}
