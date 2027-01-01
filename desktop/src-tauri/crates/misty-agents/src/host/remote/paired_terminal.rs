// Private desktop-to-desktop shells. Only reached through the authenticated,
// two-factor-checked terminal operations in remote_control::handle_frame.
use super::remote_control_dispatch::failed;
use super::{random_id, str_arg, u16_arg, DispatchOutcome, IncomingRequest, RemoteControl};
use crate::host::projects::project_folders::Refusal;
use crate::host::remote::ssh_projects::{is_ssh, SshProjects};
use crate::host::terminals::{OpenRequest as TerminalOpenRequest, PAIRED_PREFIX};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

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
            && host
                .device_trust
                .verify_device_key(&self.device, &self.key)
                .is_ok()
            && if is_ssh(&self.folder) {
                host.project_bridge
                    .folders
                    .open_on_server(&self.folder)
                    .is_ok()
            } else {
                host.project_bridge.folders.still_linked(&self.folder)
                    || host
                        .engines
                        .personal_folders(&self.account)
                        .contains(&self.folder)
            }
    }
}
fn denied() -> Refusal {
    (
        "denied",
        "That terminal or folder isn't available to this device.".into(),
    )
}

fn screen_size(args: &Value) -> (u16, u16) {
    let given = |key: &str, usual: u64, most: u64| {
        args[key].as_u64().unwrap_or(usual).clamp(2, most) as u16
    };
    (given("cols", 100, 500), given("rows", 30, 250))
}

fn owner_prefix(account: &str, request: &IncomingRequest) -> String {
    let key = json!([account, request.from_device_id, request.from_jkt]).to_string();
    let digest = format!("{:x}", Sha256::digest(key.as_bytes()));
    format!("{PAIRED_PREFIX}{}-", &digest[..32])
}

fn exact_root(roots: &BTreeSet<PathBuf>, args: &Value) -> Result<PathBuf, Refusal> {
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
    fn paired_account(&self) -> Result<String, Refusal> {
        self.realtime
            .status()
            .account
            .filter(|id| !id.is_empty() && id != "local")
            .ok_or_else(denied)
    }

    /// The terminals on SSH servers, when this is one of them.
    pub(super) fn over_ssh(&self, id: &str) -> Option<&Arc<SshProjects>> {
        self.project_bridge
            .servers_over_ssh()
            .filter(|ssh| ssh.has_terminal(id))
    }

    /// What another device does with its own terminals here. It never reaches one the person opened on this computer.
    pub(super) fn terminal_op(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
    ) -> Result<DispatchOutcome, Refusal> {
        let (op, args) = (request.op.as_str(), &request.args);
        if matches!(op, "terminal.list" | "terminal.open") {
            return self.paired_terminal(request, subject);
        }
        let id = str_arg(args, "id")?;
        if let Some(viewer) = self.check_paired_terminal(request, id)? {
            return self.start_paired_stream(id, args["since_seq"].as_u64(), viewer);
        }
        let ssh = self.over_ssh(id);
        let mut answer = json!({ "ok": true });
        match op {
            "terminal.input" => {
                let data = str_arg(args, "data")?;
                let bytes = data.as_bytes().to_vec();
                match ssh {
                    Some(ssh) => ssh.write_terminal(id, bytes)?,
                    None => self.terminals.write(id, bytes).map_err(failed)?,
                }
                answer = json!({ "written": data.len() });
            }
            "terminal.resize" => {
                let (cols, rows) = (u16_arg(args, "cols")?, u16_arg(args, "rows")?);
                match ssh {
                    Some(ssh) => ssh.resize_terminal(id, cols, rows)?,
                    None => self
                        .terminals
                        .resize(id, cols, rows, 0, 0)
                        .map_err(failed)?,
                }
            }
            _ => match ssh {
                Some(ssh) => ssh.close_terminal(id),
                None => self.terminals.close(id),
            },
        }
        Ok(DispatchOutcome::Now(answer))
    }

    /// Opens a terminal on a server, which takes as long as SSH needs to connect.
    fn open_ssh_terminal(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
        account: String,
        address: PathBuf,
    ) -> Result<DispatchOutcome, Refusal> {
        // An exact project, as for one on this computer.
        let known = self.project_bridge.folders.on_servers();
        if !address.to_str().is_some_and(|raw| known.contains(raw)) {
            return Err(denied());
        }
        let (ssh, at) = self
            .project_bridge
            .on_server(&address)?
            .ok_or_else(denied)?;
        let id = random_id(&owner_prefix(&account, request));
        let size = screen_size(&request.args);
        self.answer_later(request, subject, move || {
            let info = ssh.open_terminal(&id, &account, &address, &at, size)?;
            Ok(json!({
                "id": info.id, "folder": info.folder, "created": info.created,
                "running": info.running, "seq": info.seq
            }))
        })
    }

    // Only what the owner linked in Misty on this host and where their agents
    // work now, each folder by itself. Never infer authorization from another
    // shell's working directory or a Space's shared thread.
    fn personal_projects(&self, account: &str) -> BTreeSet<PathBuf> {
        self.engines
            .personal_folders(account)
            .into_iter()
            .chain(self.project_bridge.folders.workspaces())
            .filter(|folder| std::fs::canonicalize(folder).is_ok_and(|root| root == *folder))
            .filter(|path| path.parent().is_some() && path.is_dir() && path.to_str().is_some())
            .collect()
    }

    /// Only the device that opened a terminal may use it. Answers who looks on, for a request to see it.
    fn check_paired_terminal(
        &self,
        request: &IncomingRequest,
        id: &str,
    ) -> Result<Option<Viewer>, Refusal> {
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
            let terminal = match self.over_ssh(id) {
                Some(ssh) => ssh.info_of(id).map_err(|_| denied())?,
                None => self.terminals.info_of(id).map_err(|_| denied())?,
            };
            let open = if is_ssh(&terminal.folder) {
                let folders = &self.project_bridge.folders;
                folders.open_on_server(&terminal.folder).is_ok()
            } else {
                self.personal_projects(&account).contains(&terminal.folder)
            };
            if !terminal.running || !open {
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

    fn paired_terminal(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
    ) -> Result<DispatchOutcome, Refusal> {
        if request.from_device_id.is_empty() || request.from_jkt.is_empty() {
            return Err(denied());
        }
        let account = self.paired_account()?;
        let owner = owner_prefix(&account, request);
        let mut folders = self.personal_projects(&account);
        if request.op == "terminal.list" {
            let on_servers = self.project_bridge.folders.on_servers();
            folders.extend(on_servers.into_iter().map(PathBuf::from));
            let over_ssh = self
                .project_bridge
                .servers_over_ssh()
                .map(|ssh| ssh.terminals_of(&owner))
                .unwrap_or_default();
            let terminals: Vec<_> = self
                .terminals
                .list_paired(&owner)
                .into_iter()
                .chain(over_ssh)
                .filter(|info| folders.contains(&info.folder))
                .map(
                    |info| json!({"id":info.id,"folder":info.folder,"running":true,"seq":info.seq}),
                )
                .collect();
            let inventory = json!({"scope":"personal","folders":folders,"terminals":terminals});
            return Ok(DispatchOutcome::Now(inventory));
        }
        let args = &request.args;
        // Never accept an account, client id, profile or socket from the caller.
        if !args["kind"].is_null() || !args["id"].is_null() {
            return Err(denied());
        }
        if let Some(address) = args["folder"]
            .as_str()
            .map(Path::new)
            .filter(|at| is_ssh(at))
        {
            return self.open_ssh_terminal(request, subject, account, address.to_path_buf());
        }
        let folder = exact_root(&folders, args)?;
        let id = random_id(&owner);
        let client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        let (cols, rows) = screen_size(args);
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
                    cols,
                    rows,
                    pixel_width: 0,
                    pixel_height: 0,
                },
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
            json!({"folder":"/work/project","id":"paired-elsewhere"}),
        ] {
            assert!(exact_root(&roots, &args).is_err());
        }
        assert!(exact_root(&roots, &json!({"folder":"/work/project"})).is_ok());
    }

    #[test]
    fn a_linked_workspace_needs_no_agent_and_closes_when_it_is_taken_away() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let home = std::fs::canonicalize(dir.path()).unwrap();
        let project = home.join("project");
        std::fs::create_dir_all(project.join("src")).unwrap();
        let (remote, _settings, _clients, _sent) = super::super::tests::harness(&home, &runtime);
        assert!(remote.personal_projects("paired-account").is_empty());
        let folders = &remote.project_bridge.folders;
        folders.link(vec![project.clone()], None).unwrap();
        let open = remote.personal_projects("paired-account");
        assert_eq!(open, BTreeSet::from([project.clone()]));
        assert!(exact_root(&open, &json!({ "folder": project.join("src") })).is_err());
        folders.link(Vec::new(), None).unwrap();
        assert!(remote.personal_projects("paired-account").is_empty());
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
    }
}
