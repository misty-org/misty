// Private desktop-to-desktop shells. Only reached through the authenticated,
// two-factor-checked terminal operations in remote_control::handle_frame.
use super::{random_id, DispatchOutcome, IncomingRequest, RemoteControl, TerminalOpenRequest};
use crate::terminals::{bundled_tui_available, PAIRED_PREFIX};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

type Failure = (&'static str, String);

pub(super) struct Viewer {
    account: String,
    device: String,
    key: String,
    folder: PathBuf,
}

impl Viewer {
    // A long-lived stream may outlive a pairing, account or active project.
    // This runs inside the PTY output callback, so never lock its screen again.
    pub(super) fn active(&self, host: &RemoteControl) -> bool {
        host.settings.kept().remote_control
            && host.paired_account().as_ref() == Ok(&self.account)
            && super::lock(&host.trusted).get(&self.device) == Some(&self.key)
            && host
                .engines
                .personal_folders(&self.account)
                .contains(&self.folder)
    }
}
fn denied() -> Failure {
    (
        "denied",
        "That terminal or folder isn't available to this device.".into(),
    )
}

fn owner_prefix(account: &str, request: &IncomingRequest) -> String {
    let key = json!([account, request.from_device_id, request.from_jkt]).to_string();
    let digest = format!("{:x}", Sha256::digest(key.as_bytes()));
    format!("{PAIRED_PREFIX}{}-", &digest[..32])
}

fn exact_root(roots: &BTreeSet<PathBuf>, args: &Value) -> Result<PathBuf, Failure> {
    if !args["id"].is_null() {
        return Err(denied());
    }
    let raw = args["folder"].as_str().ok_or_else(denied)?;
    roots
        .iter()
        .find(|root| root.to_str() == Some(raw))
        .cloned()
        .ok_or_else(denied)
}

impl RemoteControl {
    fn paired_account(&self) -> Result<String, Failure> {
        self.realtime
            .status()
            .account
            .filter(|id| !id.is_empty() && id != "local")
            .ok_or_else(denied)
    }

    // Only personal agent projects on this host. Never infer authorization
    // from another shell's working directory or a Space's shared thread.
    fn personal_projects(&self, account: &str) -> BTreeSet<PathBuf> {
        self.engines
            .personal_folders(account)
            .into_iter()
            .filter(|folder| std::fs::canonicalize(folder).is_ok_and(|root| root == *folder))
            .filter(|path| path.parent().is_some() && path.is_dir() && path.to_str().is_some())
            .collect()
    }

    pub(super) fn check_paired_terminal(
        &self,
        request: &IncomingRequest,
        id: &str,
    ) -> Result<Option<Viewer>, Failure> {
        if !id.starts_with(PAIRED_PREFIX)
            || request.from_device_id.is_empty()
            || request.from_jkt.is_empty()
            || !matches!(
                request.op.as_str(),
                "terminal.attach" | "terminal.input" | "terminal.resize" | "terminal.close"
            )
        {
            return Err(denied());
        }
        let account = self.paired_account()?;
        if !id.starts_with(&owner_prefix(&account, request)) {
            return Err(denied());
        }
        if request.op != "terminal.close" {
            let terminal = self.terminals.info_of(id).map_err(|_| denied())?;
            if !terminal.running || !self.personal_projects(&account).contains(&terminal.folder) {
                return Err(denied());
            }
            if request.op == "terminal.attach" {
                return Ok(Some(Viewer {
                    account,
                    device: request.from_device_id.clone(),
                    key: request.from_jkt.clone(),
                    folder: terminal.folder,
                }));
            }
            // A reconnect keeps the private PTY but drops its viewers. Require
            // a fresh display attachment before accepting input or resize.
            // The ID above is bound to the account, device and trusted key.
            if !super::lock(&self.streams).values().any(|stream| {
                matches!(&stream.kind, super::StreamKind::Terminal { terminal_id } if terminal_id == id)
            }) {
                return Err(denied());
            }
        }
        Ok(None)
    }

    pub(super) fn paired_terminal(
        &self,
        request: &IncomingRequest,
    ) -> Result<DispatchOutcome, Failure> {
        if request.from_device_id.is_empty() || request.from_jkt.is_empty() {
            return Err(denied());
        }
        let account = self.paired_account()?;
        let owner = owner_prefix(&account, request);
        let folders = self.personal_projects(&account);
        if request.op == "terminal.list" {
            let terminals: Vec<_> = self
                .terminals
                .list_paired(&owner)
                .into_iter()
                .filter(|info| folders.contains(&info.folder))
                .map(
                    |info| json!({"id":info.id,"folder":info.folder,"running":true,"seq":info.seq}),
                )
                .collect();
            let mut inventory = json!({"scope":"personal","folders":folders,"terminals":terminals});
            if bundled_tui_available() {
                inventory["herdr"] = json!(true);
            }
            return Ok(DispatchOutcome::Now(inventory));
        }
        let args = &request.args;
        let folder = exact_root(&folders, args)?;
        // Never accept an account, client id, profile or socket from the caller.
        // A paired Herdr server has its own persistent namespace per approved
        // root and requesting device key, separate from desktop and Space PTYs.
        let (id, tui) = match &args["kind"] {
            Value::Null => (random_id(&owner), None),
            Value::String(kind) if kind == "herdr" && bundled_tui_available() => {
                let id = random_id(&format!("{owner}herdr-"));
                let owner = protocol::TuiOwner {
                    account,
                    profile: owner,
                    window_id: "paired".into(),
                    space: None,
                };
                (id, Some(owner))
            }
            _ => return Err(denied()),
        };
        let client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        let info = self
            .terminals
            .open_paired(
                client,
                TerminalOpenRequest {
                    id,
                    account: None,
                    window: "remote".into(),
                    folder,
                    lent: Vec::new(),
                    engine_folders: Vec::new(),
                    env: Vec::new(),
                    cols: args["cols"].as_u64().unwrap_or(100).clamp(2, 500) as u16,
                    rows: args["rows"].as_u64().unwrap_or(30).clamp(2, 250) as u16,
                },
                tui,
            )
            .map_err(|_| {
                (
                    "failed",
                    "Could not open a terminal in that project.".into(),
                )
            })?;
        Ok(DispatchOutcome::Now(json!({
            "id": info.id, "folder": info.folder, "created":info.created,
            "running":info.running,"seq":info.seq
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_exact_projects_open_and_the_receiver_issues_ids() {
        let roots = BTreeSet::from([PathBuf::from("/work/project")]);
        for args in [
            json!({}),
            json!({"folder":"/work"}),
            json!({"folder":"/work/project/sub"}),
            json!({"folder":"/work/project/../project"}),
            json!({"folder":"/work/project","id":"tui-elsewhere"}),
        ] {
            assert!(exact_root(&roots, &args).is_err());
        }
        assert!(exact_root(&roots, &json!({"folder":"/work/project"})).is_ok());
    }

    #[test]
    fn reconnect_is_bound_to_account_device_and_trusted_key() {
        let mut request: IncomingRequest = serde_json::from_value(json!({
            "request_id":"test", "from_device_id":"device", "from_jkt":"key", "op":"terminal.list"
        }))
        .unwrap();
        let prefix = owner_prefix("a", &request);
        request.op = "terminal.attach".into();
        assert_eq!(owner_prefix("a", &request), prefix);
        assert_ne!(owner_prefix("b", &request), prefix);
        request.from_device_id = "other".into();
        assert_ne!(owner_prefix("a", &request), prefix);
        request.from_device_id = "device".into();
        request.from_jkt = "new-key".into();
        assert_ne!(owner_prefix("a", &request), prefix);
        assert!(!protocol::valid_tui_id(&random_id(&prefix)));
    }
}
