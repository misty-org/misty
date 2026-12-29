use super::{
    engine_modes, is_live, live, AppHandle, Manager, MistyRuntime, PathBuf, RunFacts, Value,
};
use crate::agents::run_control::{tool_policy, worker_target};
use crate::browser::profiles;
use crate::engines::modes::ModeKind;
use crate::repository::{clones, commands, worker_checkout};
use misty_core::storage::store::Store;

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
    target: Option<worker_target::Selection>,
    epoch: u64,
}

fn owns_worker(id: &str, parent: &Value, child: &Value) -> bool {
    !id.is_empty()
        && parent["account"]
            .as_str()
            .is_some_and(|a| !a.trim().is_empty())
        && parent["account"] == child["account"]
        && parent["agent_id"] == child["agent_id"]
        && parent["space_id"] == child["space_id"]
        && parent["parent_run_id"].as_str().unwrap_or("").is_empty()
        && parent["delegated_from"].as_str().unwrap_or("").is_empty()
        && parent["trigger"] != "delegated"
        && child["trigger"] == "delegated"
        && child["parent_run_id"] == id
        && child["delegated_from"] == id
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
        && ["resumed_from", "browser", "buddy"]
            .iter()
            .all(|key| child[*key].is_null())
        && parent["permission_mode"] == "supervised"
        && parent["collaboration_mode"] != "plan"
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
    let target = worker_target::Selection::launched(body)?;
    if let Some(target) = target.as_ref() {
        if !worker_target::consume(
            id,
            &parent.account,
            parent.body["engine"]["id"].as_str().ok_or(REFUSED)?,
            engine,
            target,
        ) {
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
    }

    pub(super) fn verify(&self) -> Result<(), String> {
        if self.current() {
            Ok(())
        } else {
            Err(REJECTED.into())
        }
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
    use super::permitted;
    use serde_json::json;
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
            ("engine", json!({"id":"claude","fresh":false})),
            ("parent_run_id", json!("unknown")),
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

    #[test]
    fn only_the_owning_top_level_run_can_stop_a_local_child() {
        let p = json!({"account":"owner", "agent_id":"agent", "space_id":"a"});
        let c = json!({"account":"owner", "agent_id":"agent", "space_id":"a",
            "trigger":"delegated", "delegated_from":"p", "parent_run_id":"p"});
        assert!(super::owns_worker("p", &p, &c));
        assert!(!super::owns_worker("other", &p, &c));
        for field in [
            "account",
            "agent_id",
            "space_id",
            "trigger",
            "delegated_from",
            "parent_run_id",
        ] {
            let mut other = c.clone();
            other[field] = json!("other");
            assert!(!super::owns_worker("p", &p, &other));
        }
        let mut nested = p.clone();
        nested["parent_run_id"] = json!("another");
        assert!(!super::owns_worker("p", &nested, &c));
    }
}
