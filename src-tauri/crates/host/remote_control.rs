use std::collections::{HashMap, VecDeque};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use protocol::RemoteAuditEntry;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::engines::Engines;
use crate::realtime::Realtime;
use crate::runs::Runs;
use crate::settings::Settings;
use crate::terminals::Terminals;

const TRUSTED_FILE: &str = "trusted_devices.json";
const AUDIT_FILE: &str = "remote_control_audit.jsonl";
const AUDIT_KEEP_MS: u64 = 90 * 24 * 60 * 60 * 1000;
const MAX_SEEN_JTIS: usize = 512;
const MAX_READ_BYTES: usize = 256 * 1024;
const MAX_LIST_ENTRIES: usize = 500;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            if cfg!(target_os = "macos") {
                "Mac".to_owned()
            } else {
                "Windows PC".to_owned()
            }
        })
}

fn host_platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else {
        "windows"
    }
}

#[derive(Deserialize)]
struct IncomingRequest {
    request_id: String,
    from_device_id: String,
    #[serde(default)]
    from_jkt: String,
    op: String,
    #[serde(default)]
    args: Value,
    #[serde(default)]
    proof: String,
}

#[derive(Default, Serialize, Deserialize)]
struct TrustedDevices {
    keys: HashMap<String, String>,
}

pub(crate) struct RemoteControl {
    device_id: Mutex<Option<String>>,
    trusted_path: PathBuf,
    audit_path: PathBuf,
    settings: Arc<Settings>,
    runs: Arc<Runs>,
    terminals: Arc<Terminals>,
    engines: Arc<Engines>,
    realtime: Arc<Realtime>,
    trusted: Mutex<HashMap<String, String>>,
    seen_jtis: Mutex<VecDeque<(String, u64)>>,
    audit_lock: Mutex<()>,
}

impl RemoteControl {
    pub(crate) fn new(
        dir: &Path,
        settings: Arc<Settings>,
        runs: Arc<Runs>,
        terminals: Arc<Terminals>,
        engines: Arc<Engines>,
        realtime: Arc<Realtime>,
    ) -> Arc<Self> {
        let trusted_path = dir.join(TRUSTED_FILE);
        let audit_path = dir.join(AUDIT_FILE);
        let stored: TrustedDevices =
            crate::herdr::persist::io::load_json(&trusted_path).unwrap_or_default();
        let control = Arc::new(Self {
            device_id: Mutex::new(None),
            trusted_path,
            audit_path,
            settings,
            runs,
            terminals,
            engines,
            realtime,
            trusted: Mutex::new(stored.keys),
            seen_jtis: Mutex::new(VecDeque::new()),
            audit_lock: Mutex::new(()),
        });
        control.prune_audit();
        control
    }

    pub(crate) fn set_device_id(&self, device_id: Option<String>) {
        *lock(&self.device_id) = device_id;
    }

    pub(crate) fn send_hello(&self) {
        let frame = json!({
            "type": "host.hello",
            "name": computer_name(),
            "platform": host_platform(),
            "remote_control": self.settings.kept().remote_control,
        });
        self.realtime.send_raw(frame.to_string());
    }

    pub(crate) fn trust(&self, device_id: String, jkt: String) -> std::io::Result<()> {
        let mut trusted = lock(&self.trusted);
        trusted.insert(device_id, jkt);
        let stored = TrustedDevices {
            keys: trusted.clone(),
        };
        crate::herdr::persist::io::save_json_to_path(&self.trusted_path, &stored)
    }

    pub(crate) fn audit(&self, limit: usize) -> Vec<RemoteAuditEntry> {
        let _guard = lock(&self.audit_lock);
        let Ok(raw) = std::fs::read_to_string(&self.audit_path) else {
            return Vec::new();
        };
        let mut entries: Vec<RemoteAuditEntry> = raw
            .lines()
            .filter_map(|line| serde_json::from_str::<RemoteAuditEntry>(line).ok())
            .collect();
        entries.reverse();
        if limit > 0 && entries.len() > limit {
            entries.truncate(limit);
        }
        entries
    }

    pub(crate) fn handle_frame(self: &Arc<Self>, frame: &Value) {
        if frame["type"].as_str() != Some("host.request") {
            return;
        }
        let Ok(request) = serde_json::from_value::<IncomingRequest>(frame.clone()) else {
            return;
        };
        let subject = subject_of(&request.op, &request.args);
        if !self.settings.kept().remote_control {
            self.record_audit(
                &request.from_device_id,
                &request.op,
                &subject,
                "refused",
                "off",
            );
            self.reply_error(
                &request.request_id,
                "off",
                "Remote control is off on this computer.",
            );
            return;
        }
        let target_device = lock(&self.device_id).clone().unwrap_or_default();
        let args_bytes = compact_args(&request.args);
        let proof_req = session::HostRequest {
            request_id: &request.request_id,
            target_device_id: &target_device,
            op: &request.op,
            args: &args_bytes,
            issued_at: now_secs(),
        };
        let verified = match session::verify_host_proof(
            &request.proof,
            &proof_req,
            &request.from_jkt,
            now_secs(),
        ) {
            Ok(verified) => verified,
            Err(_) => {
                self.record_audit(
                    &request.from_device_id,
                    &request.op,
                    &subject,
                    "refused",
                    "invalid_proof",
                );
                self.reply_error(
                    &request.request_id,
                    "invalid_proof",
                    "The request's proof is not valid.",
                );
                return;
            }
        };
        if !self.remember_jti(&verified.jti) {
            self.record_audit(
                &request.from_device_id,
                &request.op,
                &subject,
                "refused",
                "replay",
            );
            self.reply_error(
                &request.request_id,
                "invalid_proof",
                "That request was already seen.",
            );
            return;
        }
        if !self.check_tofu(&request.from_device_id, &verified.jkt) {
            self.record_audit(
                &request.from_device_id,
                &request.op,
                &subject,
                "refused",
                "device_key_changed",
            );
            self.reply_error(
                &request.request_id,
                "device_key_changed",
                "That device's key changed; confirm it on this computer first.",
            );
            return;
        }
        match self.dispatch(&request.op, &request.args) {
            Ok(result) => {
                self.record_audit(&request.from_device_id, &request.op, &subject, "allowed", "");
                self.reply_ok(&request.request_id, result);
            }
            Err((code, message)) => {
                self.record_audit(
                    &request.from_device_id,
                    &request.op,
                    &subject,
                    "refused",
                    code,
                );
                self.reply_error(&request.request_id, code, &message);
            }
        }
    }

    fn remember_jti(&self, jti: &str) -> bool {
        let now = now_secs();
        let mut seen = lock(&self.seen_jtis);
        while let Some((_, at)) = seen.front() {
            if now.saturating_sub(*at) > session::HOST_PROOF_MAX_AGE_SECS * 2 {
                seen.pop_front();
            } else {
                break;
            }
        }
        if seen.iter().any(|(existing, _)| existing == jti) {
            return false;
        }
        if seen.len() >= MAX_SEEN_JTIS {
            seen.pop_front();
        }
        seen.push_back((jti.to_owned(), now));
        true
    }

    fn check_tofu(&self, device_id: &str, jkt: &str) -> bool {
        let mut trusted = lock(&self.trusted);
        match trusted.get(device_id) {
            Some(pinned) => pinned == jkt,
            None => {
                trusted.insert(device_id.to_owned(), jkt.to_owned());
                let stored = TrustedDevices {
                    keys: trusted.clone(),
                };
                let _ = crate::herdr::persist::io::save_json_to_path(&self.trusted_path, &stored);
                true
            }
        }
    }

    fn dispatch(&self, op: &str, args: &Value) -> Result<Value, (&'static str, String)> {
        match op {
            "status.get" => {
                let (running, waiting) = self.runs.live_count();
                let terminals = self.terminals.list();
                let engines = self.engines.list();
                Ok(json!({
                    "remote_control": self.settings.kept().remote_control,
                    "running": running,
                    "waiting": waiting,
                    "terminals": terminals.len(),
                    "engines": engines.len(),
                }))
            }
            "terminal.list" => {
                let list: Vec<Value> = self
                    .terminals
                    .list()
                    .into_iter()
                    .map(|item| {
                        json!({
                            "id": item.id,
                            "title": item.title,
                            "seq": item.seq,
                            "created": item.created,
                        })
                    })
                    .collect();
                Ok(json!({ "terminals": list }))
            }
            "terminal.input" => {
                let id = str_arg(args, "id")?;
                let input = str_arg(args, "data")?;
                self.terminals
                    .write(id, input.as_bytes().to_vec())
                    .map_err(|err| ("failed", err.to_string()))?;
                Ok(json!({ "written": input.len() }))
            }
            "terminal.resize" => {
                let id = str_arg(args, "id")?;
                let cols = u16_arg(args, "cols")?;
                let rows = u16_arg(args, "rows")?;
                self.terminals
                    .resize(id, cols, rows)
                    .map_err(|err| ("failed", err.to_string()))?;
                Ok(json!({ "ok": true }))
            }
            "terminal.close" => {
                let id = str_arg(args, "id")?;
                self.terminals.close(id);
                Ok(json!({ "ok": true }))
            }
            "folder.list" => {
                let target = self.authorized_path(str_arg(args, "path")?)?;
                let mut items = Vec::new();
                let entries =
                    std::fs::read_dir(&target).map_err(|err| ("failed", err.to_string()))?;
                for entry in entries.flatten().take(MAX_LIST_ENTRIES) {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let kind = entry
                        .file_type()
                        .ok()
                        .map(|ft| {
                            if ft.is_dir() {
                                "dir"
                            } else if ft.is_symlink() {
                                "link"
                            } else {
                                "file"
                            }
                        })
                        .unwrap_or("other");
                    items.push(json!({ "name": name, "kind": kind }));
                }
                Ok(json!({ "entries": items }))
            }
            "folder.read" => {
                let target = self.authorized_path(str_arg(args, "path")?)?;
                let bytes = std::fs::read(&target).map_err(|err| ("failed", err.to_string()))?;
                let truncated = bytes.len() > MAX_READ_BYTES;
                let slice = if truncated {
                    &bytes[..MAX_READ_BYTES]
                } else {
                    &bytes[..]
                };
                Ok(json!({
                    "text": String::from_utf8_lossy(slice),
                    "truncated": truncated,
                }))
            }
            "usage.get" => {
                let runs = self.runs.list();
                Ok(json!({ "runs": runs.len() }))
            }
            _ => Err(("unsupported", format!("Operation {op} is not supported."))),
        }
    }

    fn authorized_path(&self, raw: &str) -> Result<PathBuf, (&'static str, String)> {
        let path = Path::new(raw);
        if !path.is_absolute()
            || path
                .components()
                .any(|component| matches!(component, Component::ParentDir))
        {
            return Err(("denied", "Path must be absolute without parent traversal.".into()));
        }
        let canonical =
            std::fs::canonicalize(path).map_err(|_| ("not_found", "Folder or file not found.".into()))?;
        let roots: Vec<PathBuf> = self
            .engines
            .list()
            .into_iter()
            .filter_map(|info| info.folder)
            .filter_map(|folder| std::fs::canonicalize(folder).ok())
            .collect();
        if roots.iter().any(|root| canonical.starts_with(root)) {
            Ok(canonical)
        } else {
            Err(("denied", "That path is not inside an active agent folder.".into()))
        }
    }

    fn reply_ok(&self, request_id: &str, result: Value) {
        let frame = json!({
            "type": "host.answer",
            "request_id": request_id,
            "ok": true,
            "result": result,
        });
        self.realtime.send_raw(frame.to_string());
    }

    fn reply_error(&self, request_id: &str, code: &str, message: &str) {
        let frame = json!({
            "type": "host.answer",
            "request_id": request_id,
            "ok": false,
            "error": { "code": code, "message": message },
        });
        self.realtime.send_raw(frame.to_string());
    }

    fn record_audit(
        &self,
        from_device_id: &str,
        op: &str,
        subject: &str,
        outcome: &str,
        detail: &str,
    ) {
        let entry = RemoteAuditEntry {
            at_ms: now_ms(),
            from_device_id: from_device_id.to_owned(),
            op: op.to_owned(),
            subject: subject.to_owned(),
            outcome: outcome.to_owned(),
            detail: detail.to_owned(),
        };
        let Ok(line) = serde_json::to_string(&entry) else {
            return;
        };
        let _guard = lock(&self.audit_lock);
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.audit_path)
        {
            let _ = writeln!(file, "{line}");
        }
    }

    fn prune_audit(&self) {
        let _guard = lock(&self.audit_lock);
        let Ok(raw) = std::fs::read_to_string(&self.audit_path) else {
            return;
        };
        let cutoff = now_ms().saturating_sub(AUDIT_KEEP_MS);
        let kept: Vec<String> = raw
            .lines()
            .filter_map(|line| serde_json::from_str::<RemoteAuditEntry>(line).ok())
            .filter(|entry| entry.at_ms >= cutoff)
            .filter_map(|entry| serde_json::to_string(&entry).ok())
            .collect();
        let _ = std::fs::write(&self.audit_path, kept.join("\n") + if kept.is_empty() { "" } else { "\n" });
    }
}

fn compact_args(args: &Value) -> Vec<u8> {
    if args.is_null() {
        return b"{}".to_vec();
    }
    serde_json::to_vec(args).unwrap_or_else(|_| b"{}".to_vec())
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, (&'static str, String)> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ("invalid", format!("Missing {key}.")))
}

fn u16_arg(args: &Value, key: &str) -> Result<u16, (&'static str, String)> {
    args.get(key)
        .and_then(Value::as_u64)
        .and_then(|value| u16::try_from(value).ok())
        .filter(|&value| value > 0)
        .ok_or_else(|| ("invalid", format!("Invalid {key}.")))
}

fn subject_of(op: &str, args: &Value) -> String {
    match op {
        "terminal.input" => {
            let bytes = args
                .get("data")
                .and_then(Value::as_str)
                .map_or(0, str::len);
            let id = args.get("id").and_then(Value::as_str).unwrap_or("");
            format!("{id}: input, {bytes} bytes")
        }
        "terminal.resize" | "terminal.close" | "terminal.attach" => args
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        "folder.list" | "folder.read" => args
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clients::Clients;
    use crate::journal::Journal;
    use crate::notify::Notices;
    use crate::processes::Processes;
    use crate::realtime::MemoryVault;
    use protocol::HostSettingsPatch;
    use session::ProofKey;
    use tokio::sync::mpsc;

    fn harness(
        dir: &Path,
        runtime: &tokio::runtime::Runtime,
    ) -> (Arc<RemoteControl>, Arc<Settings>, mpsc::UnboundedReceiver<String>) {
        let clients = Arc::new(Clients::default());
        let journal = Arc::new(Journal::new(dir.join("runs")));
        let settings = Arc::new(Settings::load(dir.join("settings.json")));
        let notices = Arc::new(Notices::native(settings.clone()));
        let runs = Runs::new(
            journal,
            clients.clone(),
            notices,
            dir.join("api.sock"),
            None,
        );
        let processes = Processes::new(clients.clone(), runs.clone());
        let engines = Engines::new(
            clients.clone(),
            runs.clone(),
            processes,
            runtime.handle().clone(),
        );
        let terminals = Terminals::new(clients.clone());
        let realtime = Realtime::new(
            "a-test",
            Arc::new(MemoryVault::new()),
            Arc::new(|_| {}),
            Arc::new(|| 0),
        );
        let (tx, rx) = mpsc::unbounded_channel();
        realtime.set_test_outgoing(tx);
        let remote = RemoteControl::new(dir, settings.clone(), runs, terminals, engines, realtime);
        remote.set_device_id(Some("dev-computer".to_owned()));
        (remote, settings, rx)
    }

    fn signed_frame(
        key: &ProofKey,
        request_id: &str,
        from_device_id: &str,
        target: &str,
        op: &str,
        args: Value,
    ) -> Value {
        let args_bytes = compact_args(&args);
        let proof = key
            .host_proof(&session::HostRequest {
                request_id,
                target_device_id: target,
                op,
                args: &args_bytes,
                issued_at: now_secs(),
            })
            .unwrap();
        json!({
            "type": "host.request",
            "request_id": request_id,
            "from_device_id": from_device_id,
            "from_jkt": key.thumbprint(),
            "op": op,
            "args": args,
            "proof": proof,
        })
    }

    #[test]
    fn remote_control_enforces_setting_proof_replay_tofu_and_audit() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (remote, settings, mut rx) = harness(dir.path(), &runtime);
        let phone = ProofKey::generate().unwrap();

        let req = signed_frame(
            &phone,
            "req_0123456789abcdef",
            "dev-phone",
            "dev-computer",
            "status.get",
            json!({}),
        );
        remote.handle_frame(&req);
        let reply: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(reply["ok"], false);
        assert_eq!(reply["error"]["code"], "off");

        settings
            .apply(HostSettingsPatch {
                sounds: None,
                notices: None,
                remote_control: Some(true),
            })
            .unwrap();
        remote.handle_frame(&req);
        let reply: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(reply["ok"], true);
        assert_eq!(reply["result"]["remote_control"], true);

        remote.handle_frame(&req);
        let replay: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(replay["ok"], false);
        assert_eq!(replay["error"]["code"], "invalid_proof");

        let other_phone = ProofKey::generate().unwrap();
        let changed = signed_frame(
            &other_phone,
            "req_abcdef0123456789",
            "dev-phone",
            "dev-computer",
            "status.get",
            json!({}),
        );
        remote.handle_frame(&changed);
        let refused: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(refused["ok"], false);
        assert_eq!(refused["error"]["code"], "device_key_changed");

        remote
            .trust("dev-phone".to_owned(), other_phone.thumbprint().to_owned())
            .unwrap();
        let allowed = signed_frame(
            &other_phone,
            "req_fedcba9876543210",
            "dev-phone",
            "dev-computer",
            "status.get",
            json!({}),
        );
        remote.handle_frame(&allowed);
        let ok: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(ok["ok"], true);

        let secret_input = signed_frame(
            &other_phone,
            "req_1122334455667788",
            "dev-phone",
            "dev-computer",
            "terminal.input",
            json!({ "id": "t1", "data": "super-secret-password\n" }),
        );
        remote.handle_frame(&secret_input);
        let _ = rx.try_recv().unwrap();
        let audit = remote.audit(20);
        assert!(audit.len() >= 5);
        assert!(audit[0].subject.contains("input, 22 bytes"));
        assert!(!audit[0].subject.contains("super-secret-password"));

        let traversal = signed_frame(
            &other_phone,
            "req_9988776655443322",
            "dev-phone",
            "dev-computer",
            "folder.read",
            json!({ "path": "/etc/../etc/passwd" }),
        );
        remote.handle_frame(&traversal);
        let denied: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(denied["ok"], false);
        assert_eq!(denied["error"]["code"], "denied");
    }
}
