// T3 3230a8a3 SecretRequests.ts and secretRequest.ts. This tool implements
// availability only. No value, vault reference, file or reusable binding is
// returned. Even a positive check requires a separate user confirmation.
use super::{
    mcp::{result_content, tool_error},
    skills_secrets::{check_reference, CheckTarget, ReferenceCheck},
};
use crate::{
    agents::run_control::windows::account_of_window,
    browser::{app_windows, profiles},
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::oneshot;
use uuid::Uuid;

pub(super) const TOOL: &str = "request_secret_check";
const EVENT: &str = "misty://private-secret-check";
const EXPIRED: &str = "The private check is no longer available.";
const LIMIT: Duration = Duration::from_secs(120);
const LABELS: [&str; 5] = [
    "API_KEY",
    "ACCESS_TOKEN",
    "CLIENT_SECRET",
    "PASSWORD",
    "SIGNING_KEY",
];

#[derive(Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Target {
    account: String,
    profile: String,
    space_id: String,
    agent_id: String,
    channel_id: String,
    thread_id: String,
}
#[derive(Clone, PartialEq, Eq)]
struct Owner {
    target: Target,
    window: String,
    device: String,
    epoch: u64,
}
fn owner_of(body: &Value, epoch: u64) -> Option<Owner> {
    if body["private_secret_check"] != true
        || body["trigger"] != "message"
        || body["execution_mode"] != "user"
        || body["hosted"] == true
        || body["computer_use"] == true
        || body["private_scratch"] == true
        || body["private_attachments"] == true
        || [
            "parent_run_id",
            "delegated_from",
            "private_worktree",
            "task_id",
        ]
        .iter()
        .any(|key| !body[key].is_null())
    {
        return None;
    }
    fn id(value: &Value) -> Option<String> {
        value
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))
            .map(str::to_owned)
    }
    let target = Target {
        account: id(&body["account"])?,
        profile: id(&body["profile"])?,
        space_id: id(&body["space_id"])?,
        agent_id: id(&body["agent_id"])?,
        channel_id: id(&body["engine"]["channel"])?,
        thread_id: id(&body["conversation_id"])?,
    };
    if body["engine"]["space"] != target.space_id || !app_windows::valid_key(&target.space_id) {
        return None;
    }
    Some(Owner {
        window: id(&body["window_label"])?,
        device: id(&body["origin_device_id"])?,
        target,
        epoch,
    })
}
// thread_runner uses thisComputerDeviceId for the origin, including on
// this computer. The server-device ID belongs to a different namespace.
fn matches_device(owner: &Owner, snapshot: &Value) -> bool {
    let device = &snapshot["device"];
    device["status"] == "online" && device["id"] == owner.device
}
async fn local(app: &AppHandle, owner: &Owner) -> bool {
    app.state::<crate::app::runtime::MistyRuntime>()
        .agents
        .device_snapshot()
        .await
        .is_ok_and(|snapshot| matches_device(owner, &snapshot))
}

fn current(run: &str) -> Option<Owner> {
    if !super::runs::is_live(run) {
        return None;
    }
    let owner = owner_of(&super::runs::request_of(run)?, profiles::account_epoch())?;
    let window = app_windows::window_state(&owner.window)?;
    if !app_windows::is_person_window(&owner.window)
        || account_of_window(&owner.window)? != owner.target.account
        || window.profile != owner.target.profile
        || window.space.as_ref() != Some(&owner.target.space_id)
    {
        return None;
    }
    Some(owner)
}

pub(super) fn offered(run: &str) -> Option<Value> {
    current(run)?;
    Some(json!({"name":TOOL,
      "description":"Ask the user to check local 1Password availability for one credential category. Returns only a user-confirmed status. No credential, access, handle, file, path or permission is provided. Never request or pass a value, reference or URL. Never ask in chat. Do not retry a declined check.",
      "inputSchema":{"type":"object","additionalProperties":false,"required":["label"],"properties":{"label":{"type":"string","enum":LABELS}}}
    }))
}
fn category(args: &Value) -> Option<&'static str> {
    if args.as_object()?.len() != 1 {
        return None;
    }
    LABELS.into_iter().find(|label| args["label"] == *label)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Available,
    Declined,
    TimedOut,
    Cancelled,
}
fn result(outcome: Outcome) -> Value {
    let (status,note)=match outcome{
      Outcome::Available=>("available","The user confirmed a successful local check. No credential, access or permission was provided."),
      Outcome::Declined=>("declined","The user declined. Do not ask again in chat or another way."),
      Outcome::TimedOut=>("timed_out","No answer in time. Do not request a value in chat."),
      Outcome::Cancelled=>("cancelled","This check closed. No permission was granted."),
    };
    result_content(json!({"status":status,"note":note}))
}

struct Pending {
    owner: Owner,
    id: String,
    label: &'static str,
    deadline: Instant,
    proof: Option<String>,
    checking: bool,
    reply: Option<oneshot::Sender<Outcome>>,
}
impl Pending {
    fn accepts(&self, owner: &Owner, id: &str) -> bool {
        self.id == id
            && self.owner == *owner
            && self.reply.is_some()
            && Instant::now() < self.deadline
    }
    fn answer(&mut self, proof: Option<&str>) -> Result<(), String> {
        if proof.is_some() && self.proof.as_deref() != proof {
            return Err(EXPIRED.into());
        }
        self.proof = None;
        let outcome = if proof.is_some() {
            Outcome::Available
        } else {
            Outcome::Declined
        };
        self.reply
            .take()
            .ok_or(EXPIRED)?
            .send(outcome)
            .map_err(|_| EXPIRED.into())
    }
}
#[derive(Default)]
struct Requests {
    pending: HashMap<String, Pending>,
    declined: HashMap<String, Instant>,
}
static CHECKS: LazyLock<Mutex<Requests>> = LazyLock::new(Default::default);
fn checks() -> std::sync::MutexGuard<'static, Requests> {
    CHECKS.lock().unwrap_or_else(|err| err.into_inner())
}

struct Close<'a> {
    app: &'a AppHandle,
    run: &'a str,
    window: &'a str,
}
impl Drop for Close<'_> {
    fn drop(&mut self) {
        checks().pending.remove(self.run);
        let _ = self.app.emit_to(self.window, EVENT, self.run);
    }
}
pub(super) async fn ask(app: &AppHandle, run: &str, args: &Value) -> Value {
    let Some(label) = category(args) else {
        return tool_error(
            "Only a supported credential category is accepted. Do not pass any other data.".into(),
        );
    };
    let Some(owner) = current(run) else {
        return tool_error(EXPIRED.into());
    };
    if !local(app, &owner).await || current(run).as_ref() != Some(&owner) {
        return tool_error(EXPIRED.into());
    }
    let (reply, mut answer) = oneshot::channel();
    {
        let mut requests = checks();
        requests.declined.retain(|_, until| Instant::now() < *until);
        if requests.declined.contains_key(run) {
            return result(Outcome::Declined);
        }
        if requests.pending.contains_key(run) {
            return tool_error("A private check is already pending.".into());
        }
        requests.pending.insert(
            run.to_owned(),
            Pending {
                owner: owner.clone(),
                id: Uuid::new_v4().to_string(),
                label,
                deadline: Instant::now() + LIMIT,
                proof: None,
                checking: false,
                reply: Some(reply),
            },
        );
    }
    let _cleanup = Close {
        app,
        run,
        window: &owner.window,
    };
    if app.emit_to(owner.window.as_str(), EVENT, run).is_err() {
        return result(Outcome::Cancelled);
    }
    let deadline = tokio::time::sleep(LIMIT);
    tokio::pin!(deadline);
    let outcome = loop {
        tokio::select! {
          _=&mut deadline=>break Outcome::TimedOut,
          next=&mut answer=>break next.unwrap_or(Outcome::Cancelled),
          _=tokio::time::sleep(Duration::from_secs(1))=>if current(run).as_ref()!=Some(&owner){break Outcome::Cancelled}
        }
    };
    if current(run).as_ref() != Some(&owner) {
        return result(Outcome::Cancelled);
    }
    if outcome == Outcome::Declined {
        checks()
            .declined
            .insert(run.to_owned(), Instant::now() + Duration::from_secs(3600));
    }
    result(outcome)
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum Action {
    Read,
    Check { id: String, reference: CheckTarget },
    Decline { id: String },
    Confirm { id: String, proof: String },
}

fn with_pending<T>(
    run: &str,
    owner: &Owner,
    id: &str,
    operation: impl FnOnce(&mut Pending) -> Result<T, String>,
) -> Result<T, String> {
    if current(run).as_ref() != Some(owner) {
        return Err(EXPIRED.into());
    }
    let mut requests = checks();
    let entry = requests
        .pending
        .get_mut(run)
        .filter(|p| p.accepts(owner, id))
        .ok_or(EXPIRED)?;
    operation(entry)
}

#[tauri::command]
pub(crate) async fn onepassword_review(
    webview: tauri::Webview,
    run_id: String,
    target: Target,
    operation: Action,
) -> Result<Value, String> {
    super::commands::person_window(&webview)?;
    let owner = current(&run_id)
        .filter(|o| o.window == webview.label() && o.target == target)
        .ok_or(EXPIRED)?;
    let run = &run_id;
    if matches!(&operation, Action::Check { .. } | Action::Confirm { .. })
        && !local(webview.app_handle(), &owner).await
    {
        return Err(EXPIRED.into());
    }
    match operation {
        Action::Read => {
            let requests = checks();
            Ok(requests
                .pending
                .get(run)
                .filter(|item| item.accepts(&owner, &item.id))
                .map_or(Value::Null, |item| json!({"id":item.id,"label":item.label})))
        }
        Action::Check { id, reference } => {
            with_pending(run, &owner, &id, |p| {
                if p.checking {
                    return Err(EXPIRED.into());
                }
                p.checking = true;
                p.proof = None;
                Ok(())
            })?;
            let status = check_reference(&reference, false).await;
            with_pending(run, &owner, &id, |p| {
                p.checking = false;
                p.proof = (status == ReferenceCheck::Ready).then(|| Uuid::new_v4().to_string());
                Ok(json!({"status":status,"proof":p.proof}))
            })
        }
        Action::Decline { id } => with_pending(run, &owner, &id, |p| {
            p.answer(None)?;
            Ok(Value::Null)
        }),
        Action::Confirm { id, proof } => with_pending(run, &owner, &id, |p| {
            p.answer(Some(&proof))?;
            Ok(Value::Null)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body() -> Value {
        json!({"private_secret_check":true,"account":"person","profile":"profile","origin_device_id":"this-device","agent_id":"bot","space_id":"space","window_label":"window-private","trigger":"message","execution_mode":"user","engine":{"space":"space","channel":"channel"},"conversation_id":"thread"})
    }
    fn fixture() -> (Pending, oneshot::Receiver<Outcome>) {
        let (reply, answer) = oneshot::channel();
        (
            Pending {
                owner: owner_of(&body(), 4).unwrap(),
                id: "request".into(),
                deadline: Instant::now() + LIMIT,
                label: "API_KEY",
                proof: None,
                checking: false,
                reply: Some(reply),
            },
            answer,
        )
    }

    #[test]
    fn secret_request_allows_only_a_known_category_never_values_or_requested_paths() {
        assert_eq!(
            category(&json!({"label":"CLIENT_SECRET"})),
            Some("CLIENT_SECRET")
        );
        for input in [
            json!({}),
            json!({"label":"op://vault/item/field"}),
            json!({"label":"API_KEY","value":"raw"}),
            json!({"label":"PASSWORD","delivery":"file"}),
            json!({"label":"SIGNING_KEY","url":"https://example.com"}),
        ] {
            assert_eq!(category(&input), None);
        }
    }
    #[test]
    fn secret_request_binds_the_thread_runner_device_and_rejects_foreign_or_revoked_ids() {
        let owner = owner_of(&body(), 4).unwrap();
        let snapshot = |id: &str, status: &str| json!({"device":{"id":id,"status":status}});
        assert!(matches_device(&owner, &snapshot("this-device", "online")));
        assert!(!matches_device(&owner, &snapshot("other-device", "online")));
        assert!(!matches_device(&owner, &snapshot("this-device", "revoked")));
        assert!(!matches_device(&owner, &Value::Null));
    }

    #[test]
    fn secret_request_rejects_shared_delegated_background_and_changed_sessions() {
        for (key, value) in [
            ("private_secret_check", json!(false)),
            ("hosted", json!(true)),
            ("origin_device_id", Value::Null),
            ("computer_use", json!(true)),
            ("parent_run_id", json!("parent")),
            ("task_id", json!("task")),
            ("trigger", json!("delegated")),
            ("execution_mode", json!("agent")),
            ("private_scratch", json!(true)),
            ("window_label", json!("")),
        ] {
            let mut request = body();
            request[key] = value;
            assert!(owner_of(&request, 4).is_none());
        }
        let (mut waiting, _response) = fixture();
        assert!(!waiting.accepts(&owner_of(&body(), 5).unwrap(), "request"));
        assert!(!waiting.accepts(&waiting.owner, "other"));
        for key in [
            "account",
            "profile",
            "agent_id",
            "conversation_id",
            "window_label",
        ] {
            let mut request = body();
            request[key] = json!("other");
            assert!(!waiting.accepts(&owner_of(&request, 4).unwrap(), "request"));
        }
        for key in ["space", "channel"] {
            let mut request = body();
            request["engine"][key] = json!("other");
            if key == "space" {
                request["space_id"] = json!("other");
            }
            assert!(!waiting.accepts(&owner_of(&request, 4).unwrap(), "request"));
        }
        assert!(waiting.accepts(&waiting.owner, "request"));
        waiting.deadline = Instant::now();
        assert!(!waiting.accepts(&waiting.owner, "request"));
    }
    #[test]
    fn secret_request_needs_a_successful_check_and_a_separate_single_confirmation() {
        let (mut waiting, mut response) = fixture();
        assert!(waiting.answer(Some("made up")).is_err());
        waiting.proof = Some("local approval".into());
        assert!(waiting.answer(Some("stale")).is_err());
        assert!(response.try_recv().is_err());
        waiting.answer(Some("local approval")).unwrap();
        assert!(waiting.answer(None).is_err());
        let outcome = response.try_recv().unwrap();
        assert!(outcome == Outcome::Available);
        let output = result(outcome).to_string();
        assert!(
            output.contains("available")
                && !output.contains("local approval")
                && !output.contains("API_KEY")
        );
        let (mut other, mut declined) = fixture();
        other.answer(None).unwrap();
        assert!(declined.try_recv().unwrap() == Outcome::Declined);
    }
}
