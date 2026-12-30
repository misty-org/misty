use serde_json::json;

use super::*;

#[test]
fn the_matrix_follows_the_brief() {
    let claude = Capabilities::for_engine(EngineKind::Claude);
    assert!(claude.turns.supports_active_steering);
    assert!(claude.threads.can_rollback_thread);
    assert!(!claude.threads.can_read_thread_snapshot);
    assert!(!claude.streaming.streams_tool_output);
    assert!(claude.caps.native_budget);
    assert!(claude.caps.counts_during_turn);
    assert_eq!(claude.limits.source, LimitsSource::Native);

    let codex = Capabilities::for_engine(EngineKind::Codex);
    assert!(codex.threads.can_read_thread_snapshot);
    assert!(codex.checkpointing.provider_can_rollback_conversation);
    assert!(codex.sessions.supports_runtime_mode_switch_in_session);
    assert!(!codex.caps.native_budget);
    assert!(codex.caps.counts_during_turn);

    let acp = Capabilities::for_engine(EngineKind::ACP);
    assert!(acp.turns.supports_active_steering);
    assert!(acp.turns.active_steering_interrupts_tools);
    assert!(!acp.threads.can_rollback_thread);
    assert!(!acp.checkpointing.provider_can_rollback_conversation);
    assert!(!acp.planning.emits_proposed_plan);
    assert_eq!(acp.runtime_policy.enforcement, Enforcement::ClientBoundary);
    assert!(!acp.approvals.approvals_have_native_request_ids);
    assert!(!acp.caps.counts_during_turn);

    let grok = Capabilities::for_engine(EngineKind::GROK);
    assert!(grok.planning.emits_proposed_plan);
    assert!(grok.turns.supports_active_steering);

    let agy = Capabilities::for_engine(EngineKind::AGY);
    assert!(agy.sessions.supports_runtime_mode_switch_in_session);
    assert!(agy.turns.supports_active_steering);
    assert!(!agy.turns.active_steering_interrupts_tools);
    assert!(agy.turns.active_steering_accepts_attachments);
    assert!(agy.subagents.supports_subagents);
    assert!(!agy.planning.emits_proposed_plan);

    let devin = Capabilities::for_engine(EngineKind::DEVIN);
    assert!(devin.turns.supports_active_steering);
    assert!(!devin.turns.active_steering_interrupts_tools);
    assert!(!devin.turns.active_steering_accepts_attachments);
}

#[test]
fn every_engine_interrupts_and_queues() {
    for engine in EngineKind::ALL {
        let caps = Capabilities::for_engine(engine);
        assert!(caps.turns.supports_interrupt, "{engine:?}");
        assert!(caps.turns.supports_queued_messages, "{engine:?}");
        assert!(
            caps.approvals.approval_callbacks_are_live_only,
            "{engine:?}"
        );
    }
}

#[test]
fn the_acp_handshake_narrows_and_widens_only_its_own_fields() {
    let mut caps = Capabilities::for_engine(EngineKind::ACP);
    caps.apply_acp_initialize(&json!({
        "agentCapabilities": {
            "loadSession": true,
            "promptCapabilities": { "image": true },
            "sessionCapabilities": { "fork": {} }
        }
    }));
    assert!(caps.turns.supports_native_resume);
    assert!(caps.threads.can_fork_thread);
    assert!(!caps.threads.can_fork_from_turn);
    assert!(caps.tools.accepts_images);
    assert!(caps.turns.supports_active_steering);
    assert!(caps.turns.active_steering_accepts_attachments);
    assert!(!caps.threads.can_rollback_thread);

    caps.apply_acp_initialize(&json!({
        "agentCapabilities": {
            "sessionCapabilities": { "steer": {} }
        }
    }));
    assert!(caps.turns.supports_active_steering);
    assert!(!caps.turns.active_steering_interrupts_tools);

    let mut agy = Capabilities::for_engine(EngineKind::AGY);
    agy.apply_acp_initialize(&json!({ "agentCapabilities": {} }));
    assert!(!agy.turns.supports_native_resume);
    assert!(!agy.threads.can_fork_thread);
    agy.apply_acp_initialize(&json!({
        "agentCapabilities": { "sessionCapabilities": { "resume": {} } }
    }));
    assert!(agy.turns.supports_native_resume);
}

#[test]
fn session_results_say_whether_modes_and_models_switch() {
    let mut caps = Capabilities::for_engine(EngineKind::ACP);
    let result = json!({
        "sessionId": "s",
        "modes": { "currentModeId": "default", "availableModes": [
            { "id": "default", "name": "Default" }, { "id": "accept-edits", "name": "Accept edits" }
        ] },
        "configOptions": [{ "id": "model" }]
    });
    caps.apply_acp_session(&result);
    assert!(caps.sessions.supports_runtime_mode_switch_in_session);
    assert!(caps.sessions.supports_model_switch_in_session);
    assert_eq!(acp_mode_ids(&result), ["default", "accept-edits"]);
    caps.apply_acp_session(&json!({ "sessionId": "s" }));
    assert!(!caps.sessions.supports_runtime_mode_switch_in_session);
    assert!(acp_mode_ids(&json!({})).is_empty());
}

#[test]
fn capabilities_serialize_in_camel_case() {
    let value = serde_json::to_value(Capabilities::for_engine(EngineKind::Codex)).unwrap();
    assert_eq!(value["turns"]["supportsActiveSteering"], true);
    assert_eq!(value["runtimePolicy"]["enforcement"], "native");
    assert_eq!(value["limits"]["source"], "native");
    assert_eq!(value["turns"]["terminalStatusQuality"], "strong");
    let back: Capabilities = serde_json::from_value(value).unwrap();
    assert_eq!(back, Capabilities::for_engine(EngineKind::Codex));
}
