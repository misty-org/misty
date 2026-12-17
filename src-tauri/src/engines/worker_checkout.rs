//! Adapted from Orca worker-start-authority and local-worker-start (MIT, Lovecast Inc.).
use super::{
    engine_modes, is_live, live, AppHandle, Manager, MistyRuntime, PathBuf, RunFacts, Value,
};
use crate::agents::run_control::windows::account_of_window;
use crate::agents::run_control::{tool_policy, worker_target};
use crate::browser::{app_windows, profiles};
use crate::engines::{mcp::owns_worker, modes::ModeKind};
use crate::repository::{clones, commands, worker_checkout};
use storage::store::Store;

// Sent only on a definite refusal before any engine launch.
pub(super) const REJECTED: &str = "worker_checkout_rejected";
const REFUSED: &str =
    "Start a supervised worker from an active local coordinator with a linked worktree.";

#[derive(Clone)]
pub(super) struct Checkout {
    parent: String,
    thread: String,
    current: PathBuf,
    account: String,
    child: String,
    protected: Vec<PathBuf>,
    origin: Option<Origin>,
    target: Option<worker_target::Selection>,
    epoch: u64,
}

#[derive(Clone)]
struct Origin {
    device: String,
    window: String,
    profile: String,
    space: String,
}

// Channel turns carry the local agent device ID even for a message typed
// here. It is not a server device ID or proof of ownership by itself.
fn registered_origin(parent: &Value, child: &Value) -> Result<Option<Origin>, &'static str> {
    if parent["origin_device_id"].is_null() && parent["engine"]["channel"].is_null() {
        return Ok(None);
    }
    fn id(value: &Value) -> Result<String, &'static str> {
        value
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
            .ok_or(REFUSED)
    }
    let space = id(&parent["space_id"])?;
    if parent["execution_mode"] != "user"
        || parent["trigger"] != "message"
        || parent["hosted"] == true
        || parent["engine"]["space"] != space
        || child["engine"]["space"] != space
        || child["execution_mode"] != "user"
        || child["window_label"] != parent["window_label"]
        || child["profile"] != parent["profile"]
    {
        return Err(REFUSED);
    }
    id(&parent["engine"]["channel"])?;
    id(&parent["agent_id"])?;
    Ok(Some(Origin {
        device: id(&parent["origin_device_id"])?,
        window: id(&parent["window_label"])?,
        profile: id(&parent["profile"])?,
        space,
    }))
}

impl Origin {
    fn matches_device(&self, snapshot: &Value) -> bool {
        snapshot["device"]["status"] == "online" && snapshot["device"]["id"] == self.device
    }

    fn owns_window(&self, account: &str) -> bool {
        app_windows::is_person_window(&self.window)
            && account_of_window(&self.window).as_deref() == Some(account)
            && app_windows::window_state(&self.window).is_some_and(|window| {
                window.profile == self.profile && window.space.as_ref() == Some(&self.space)
            })
    }
}

fn permitted(id: &str, parent: &Value, child: &Value) -> bool {
    owns_worker(id, parent, child)
        && matches!(
            child["worker_worktree"].as_str(),
            Some("new-child" | "new-top-level")
        )
        && child["conversation_id"] == ""
        && child["engine"]["fresh"] == true
        && child["permission_mode"] == "supervised"
        && child["collaboration_mode"] == "act"
        && engine_modes::of_request(child).is_some_and(|mode| mode.kind == ModeKind::Asks)
        && !child["device_contexts"]
            .as_array()
            .is_some_and(|list| !list.is_empty())
        && [
            "resumed_from",
            "private_worktree",
            "private_scratch",
            "private_attachments",
            "browser",
            "origin_device_id",
            "computer_use",
        ]
        .iter()
        .all(|key| child[*key].is_null())
        && parent["permission_mode"] == "supervised"
        && parent["collaboration_mode"] != "plan"
        && registered_origin(parent, child).is_ok()
        && engine_modes::of_request(parent).is_some_and(|mode| mode.kind == ModeKind::Asks)
        && tool_policy::orchestration_offered(&RunFacts::of_request(id, parent), "worker-start")
}

pub(super) fn authorized(
    run: &str,
    body: &Value,
    engine: &str,
    app: &AppHandle,
) -> Result<Checkout, String> {
    let id = body["parent_run_id"].as_str().ok_or(REFUSED)?;
    let uuid = run.strip_prefix("invocation_").ok_or(REFUSED)?;
    let held = live();
    let parent = held.get(id).ok_or(REFUSED)?;
    if !matches!(engine, "claude" | "codex")
        || parent.parked
        || parent.conversation.is_empty()
        || !permitted(id, &parent.body, body)
    {
        return Err(REFUSED.into());
    }
    let origin = registered_origin(&parent.body, body)?;
    let target = worker_target::Selection::launched(body)?;
    if let Some(target) = target.as_ref() {
        // Shared channel workers can never acquire another private repository.
        if (target.repo.is_some() && origin.is_some())
            || !worker_target::consume(
                id,
                &parent.account,
                parent.body["engine"]["id"].as_str().ok_or(REFUSED)?,
                engine,
                target,
            )
        {
            return Err(REFUSED.into());
        }
    }
    Ok(Checkout {
        parent: id.to_owned(),
        thread: parent.conversation.clone(),
        account: parent.account.clone(),
        current: PathBuf::from(&parent.folder),
        child: format!("worker_{uuid}"),
        protected: commands::protected(&app.state::<MistyRuntime>()),
        origin,
        target,
        epoch: parent.account_epoch,
    })
}

impl Checkout {
    fn current(&self) -> bool {
        self.epoch == profiles::account_epoch()
            && is_live(&self.parent)
            && !super::STOPPED
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains(&self.parent)
            && self
                .origin
                .as_ref()
                .is_none_or(|origin| origin.owns_window(&self.account))
    }

    pub(super) async fn verify(&self, app: &AppHandle) -> Result<(), String> {
        if !self.current() {
            return Err(REJECTED.into());
        }
        if let Some(origin) = &self.origin {
            let snapshot = app
                .state::<MistyRuntime>()
                .agents
                .device_snapshot()
                .await
                .map_err(|_| REJECTED)?;
            if !origin.matches_device(&snapshot) || !self.current() {
                return Err(REJECTED.into());
            }
        }
        Ok(())
    }

    pub(super) fn create(self, db: &Store) -> Result<PathBuf, String> {
        if !self.current() {
            return Err(REFUSED.into());
        }
        worker_checkout::detached(
            db,
            &clones::require_git()?,
            &self.account,
            &self.thread,
            &self.current,
            &self.child,
            &self.protected,
            self.target.as_ref(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{permitted, registered_origin};
    use serde_json::json;
    #[test]
    fn worker_checkout_matches_online_device_and_original_channel_owner() {
        let parent = json!({"account":"me", "agent_id":"agent", "space_id":"space", "conversation_id":"thread",
            "engine":{"id":"claude","space":"space","channel":"channel"}, "permission_mode":"supervised",
            "collaboration_mode":"act", "window_label":"window-1", "profile":"profile",
            "origin_device_id":"local", "trigger":"message", "execution_mode":"user"});
        let child = json!({"account":"me","agent_id":"agent","space_id":"space","conversation_id":"",
            "engine":{"id":"codex","fresh":true,"space":"space"},"permission_mode":"supervised","collaboration_mode":"act",
            "trigger":"delegated","parent_run_id":"p","delegated_from":"p","worker_worktree":"new-child",
            "window_label":"window-1", "profile":"profile", "execution_mode":"user"});
        assert!(permitted("p", &parent, &child));
        let origin = registered_origin(&parent, &child).unwrap().unwrap();
        for (device, status, expected) in [
            ("local", "online", true),
            ("other", "online", false),
            ("local", "revoked", false),
            ("local", "offline", false),
        ] {
            assert_eq!(
                origin.matches_device(&json!({"device":{"id":device,"status":status}})),
                expected
            );
        }
        for (key, value) in [
            ("origin_device_id", json!(null)),
            ("hosted", json!(true)),
            ("window_label", json!("window-2")),
            ("profile", json!("new")),
            ("execution_mode", json!("agent")),
            ("trigger", json!("schedule")),
            ("space_id", json!("another")),
        ] {
            let mut changed = parent.clone();
            changed[key] = value;
            assert!(!permitted("p", &changed, &child), "{key}");
        }
    }
    #[test]
    fn worker_checkout_requires_a_live_owner_and_supervised_child_shape() {
        let mut parent = json!({"account":"a","agent_id":"agent","space_id":"one","conversation_id":"chat",
            "engine":{"id":"claude"},"permission_mode":"supervised","collaboration_mode":"act"});
        let child = json!({"account":"a","agent_id":"agent","space_id":"one","conversation_id":"",
            "engine":{"id":"claude","fresh":true},"permission_mode":"supervised","collaboration_mode":"act",
            "trigger":"delegated","parent_run_id":"p","delegated_from":"p","worker_worktree":"new-child"});
        assert!(permitted("p", &parent, &child));
        let mut top = child.clone();
        top["worker_worktree"] = json!("new-top-level");
        assert!(permitted("p", &parent, &top));
        top["permission_mode"] = json!("full");
        assert!(!permitted("p", &parent, &top));
        for (key, value) in [
            ("space_id", json!("two")),
            ("account", json!("b")),
            ("agent_id", json!("other")),
            ("worker_worktree", json!("../")),
            ("private_worktree", json!("a")),
            ("origin_device_id", json!("other")),
            ("engine", json!({"id":"claude","fresh":false})),
            ("parent_run_id", json!("unknown")),
            ("hosted", json!(true)),
            ("conversation_id", json!("chat")),
            ("permission_mode", json!("full-access")),
            ("device_contexts", json!([{}])),
        ] {
            let mut invalid = child.clone();
            invalid[key] = value;
            assert!(!permitted("p", &parent, &invalid), "{key}");
        }
        parent["collaboration_mode"] = json!("plan");
        assert!(!permitted("p", &parent, &child));
    }
}
