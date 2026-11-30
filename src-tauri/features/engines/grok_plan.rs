use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::{json, Value};

use super::acp_session::{
    jsonrpc_id_key, jsonrpc_notification, jsonrpc_result_response, AcpProcess,
};
use super::plan_review::{self, PlanReview, PlanReviewKind};
use super::{Engine, EngineEvent};

const EXIT_METHOD: &str = "x.ai/exit_plan_mode";
const TOGGLE_METHOD: &str = "_x.ai/toggle_plan_mode";
const NO_PLAN: &str = "No plan written yet.";

static KNOWN: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);

fn known(session_id: &str) -> Option<bool> {
    KNOWN
        .lock()
        .ok()
        .and_then(|map| map.as_ref()?.get(session_id).copied())
}

fn remember(session_id: &str, on: bool) {
    if let Ok(mut map) = KNOWN.lock() {
        map.get_or_insert_with(HashMap::new)
            .insert(session_id.to_string(), on);
    }
}

pub(crate) fn left_plan(session_id: &str) {
    if !session_id.is_empty() {
        remember(session_id, false);
    }
}

pub(super) fn is_exit_request(method: &str) -> bool {
    method.trim_start_matches('_') == EXIT_METHOD
}

pub(super) fn planning(permission: Option<&str>) -> bool {
    super::grok::GrokEngine.resolve_permission(permission) == "plan"
}

#[allow(
    clippy::disallowed_methods,
    reason = "reads Grok's own saved plan state in place, in its home outside the engine folders the gate grants"
)]
fn saved_on(session_id: &str) -> bool {
    let sessions = super::engine_home(Some("GROK_HOME"), ".grok").join("sessions");
    let Ok(folders) = std::fs::read_dir(&sessions) else {
        return false;
    };
    folders.flatten().any(|folder| {
        std::fs::read_to_string(folder.path().join(session_id).join("plan_mode.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .is_some_and(|state| active(&state))
    })
}

fn active(state: &Value) -> bool {
    match state {
        Value::String(text) => {
            text.eq_ignore_ascii_case("active") || text.eq_ignore_ascii_case("pending")
        }
        Value::Object(map) => map.iter().any(|(key, value)| match value {
            Value::Bool(on) => {
                *on && matches!(
                    key.as_str(),
                    "active" | "isActive" | "is_active" | "enabled"
                )
            }
            other => active(other),
        }),
        _ => false,
    }
}

pub(super) async fn sync_plan_mode(
    acp: &mut AcpProcess,
    session_id: &str,
    want: bool,
) -> Result<(), String> {
    let on = known(session_id).unwrap_or_else(|| saved_on(session_id));
    if on == want {
        remember(session_id, on);
        return Ok(());
    }
    acp.write_line(&jsonrpc_notification(
        TOGGLE_METHOD,
        json!({ "sessionId": session_id }),
    ))
    .await?;
    remember(session_id, want);
    Ok(())
}

pub(super) fn plan_request(rpc_id: &Value, params: &Value) -> EngineEvent {
    let plan = params
        .get("planContent")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|plan| !plan.is_empty())
        .unwrap_or(NO_PLAN);
    let request = jsonrpc_id_key(rpc_id).unwrap_or_else(|| rpc_id.to_string());
    let native = params
        .get("toolCallId")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map_or_else(|| request.clone(), str::to_string);
    let hash = plan_review::content_hash(plan);
    let approve = jsonrpc_result_response(rpc_id, json!({ "outcome": "approved" }));
    let changes = jsonrpc_result_response(
        rpc_id,
        json!({ "outcome": "revise", "feedback": super::PLAN_FEEDBACK_PLACEHOLDER }),
    );
    let record = PlanReview {
        plan_id: format!("grok/{native}"),
        engine: "grok".to_string(),
        session_id: params
            .get("sessionId")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        workspace_path: String::new(),
        run_id: None,
        revision: 0,
        title: title(plan),
        content: plan.to_string(),
        content_hash: hash.clone(),
        complete: true,
        review_kind: PlanReviewKind::NativeRequest,
        native_plan_id: Some(native),
        exec_permission: "auto".to_string(),
        status: plan_review::PlanStatus::AwaitingReview,
        execution: plan_review::PlanExecution::NotStarted,
        decision: None,
        decision_intent_at: None,
        applied_at: None,
        created_at: 0,
        updated_at: 0,
        superseded_by: None,
    };
    EngineEvent::PlanReviewReady {
        record: Box::new(record),
        context: json!({
            "route": "stdin",
            "contentHash": hash,
            "frames": { "approve": approve, "changes": changes },
        }),
    }
}

fn title(plan: &str) -> String {
    plan.lines()
        .map(|line| line.trim_start_matches('#').trim())
        .find(|line| !line.is_empty())
        .map(|line| line.chars().take(80).collect())
        .unwrap_or_else(|| "Grok plan".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_grok_exit_requests_with_or_without_the_extension_mark() {
        assert!(is_exit_request("_x.ai/exit_plan_mode"));
        assert!(is_exit_request("x.ai/exit_plan_mode"));
        assert!(!is_exit_request("_x.ai/ask_user_question"));
    }

    #[test]
    fn answers_carry_the_outcome_grok_reads() {
        let event = plan_request(
            &json!(7),
            &json!({ "sessionId": "s1", "toolCallId": "t1", "planContent": "# Add caching\n\nUse Redis." }),
        );
        let EngineEvent::PlanReviewReady { record, context } = event else {
            panic!("expected a plan review");
        };
        assert_eq!(record.plan_id, "grok/t1");
        assert_eq!(record.session_id, "s1");
        assert_eq!(record.title, "Add caching");
        assert_eq!(context["frames"]["approve"]["id"], 7);
        assert_eq!(
            context["frames"]["approve"]["result"]["outcome"],
            "approved"
        );
        assert_eq!(context["frames"]["changes"]["result"]["outcome"], "revise");
        assert_eq!(
            context["frames"]["changes"]["result"]["feedback"],
            super::super::PLAN_FEEDBACK_PLACEHOLDER
        );
    }

    #[test]
    fn an_empty_plan_still_opens_a_review() {
        let EngineEvent::PlanReviewReady { record, .. } =
            plan_request(&json!("r"), &json!({ "planContent": "  " }))
        else {
            panic!("expected a plan review");
        };
        assert_eq!(record.content, NO_PLAN);
        assert_eq!(record.plan_id, "grok/r");
    }

    #[test]
    fn saved_state_reads_active_or_pending_only() {
        assert!(active(&json!("Active")));
        assert!(active(&json!({ "state": "pending" })));
        assert!(active(&json!({ "active": true })));
        assert!(!active(&json!("Inactive")));
        assert!(!active(&json!({ "state": "ExitPending" })));
        assert!(!active(&json!({ "active": false })));
    }
}
