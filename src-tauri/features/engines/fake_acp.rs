#![allow(clippy::disallowed_methods)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::registry::ChildEntry;
use super::support::event_sink::{Emit, EventSink};
use super::{ProcessRegistry, TurnCore};

const AGENT: &str = r#"
import json, sys
plan = json.load(open(sys.argv[1]))
log = open(sys.argv[2], "a")
log.write(json.dumps({"argv": sys.argv[3:]}) + "\n")
log.flush()
cli = plan.get("cli", {}).get(" ".join(sys.argv[3:5]))
if cli is not None:
    sys.stdout.write(cli.get("stdout", ""))
    sys.stderr.write(cli.get("stderr", ""))
    if cli.get("file"):
        path = sys.argv[sys.argv.index(cli["file"]) + 1]
        import os
        os.makedirs(path, exist_ok=True)
        open(os.path.join(path, "export.md"), "w").write(cli.get("body", ""))
    sys.exit(cli.get("code", 0))
seen = {}
def send(message):
    sys.stdout.write(json.dumps(message) + "\n")
    sys.stdout.flush()
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    message = json.loads(line)
    log.write(json.dumps(message) + "\n")
    log.flush()
    method = message.get("method")
    if method is None or "id" not in message:
        continue
    steps = plan.get(method, {"result": {}})
    if isinstance(steps, list):
        count = seen.get(method, 0)
        seen[method] = count + 1
        step = steps[min(count, len(steps) - 1)]
    else:
        step = steps
    if step.get("stderr"):
        sys.stderr.write(step["stderr"] + "\n")
        sys.stderr.flush()
    for update in step.get("updates", []):
        send({"jsonrpc": "2.0", "method": "session/update", "params": update})
    for number, ask in enumerate(step.get("asks", [])):
        send({"jsonrpc": "2.0", "id": 9000 + number, "method": ask["method"], "params": ask.get("params", {})})
    if step.get("silent"):
        continue
    if "error" in step:
        send({"jsonrpc": "2.0", "id": message["id"], "error": step["error"]})
    else:
        send({"jsonrpc": "2.0", "id": message["id"], "result": step.get("result", {})})
    if step.get("exit"):
        sys.exit(0)
"#;

pub(crate) struct FakeAcp {
    _dir: tempfile::TempDir,
    pub(crate) bin: String,
    pub(crate) folder: PathBuf,
    log: PathBuf,
    root: PathBuf,
}

pub(crate) struct OnPath {
    _held: parking_lot::MutexGuard<'static, ()>,
    path: Option<std::ffi::OsString>,
    home: Option<Option<std::ffi::OsString>>,
}

impl OnPath {
    pub(crate) fn home(&mut self, home: &Path) {
        if self.home.is_none() {
            self.home = Some(std::env::var_os("HOME"));
        }
        std::env::set_var("HOME", home);
    }
}

impl Drop for OnPath {
    fn drop(&mut self) {
        match self.home.take() {
            Some(Some(home)) => std::env::set_var("HOME", home),
            Some(None) => std::env::remove_var("HOME"),
            None => {}
        }
        match self.path.take() {
            Some(path) => std::env::set_var("PATH", path),
            None => std::env::remove_var("PATH"),
        }
    }
}

impl FakeAcp {
    pub(crate) fn new(plan: Value) -> Option<Self> {
        let python = super::resolve::find_program("python3")?;
        let dir = tempfile::tempdir().ok()?;
        let root = dir.path().canonicalize().ok()?;
        let folder = root.join("work");
        std::fs::create_dir_all(&folder).ok()?;
        let (agent, plan_path, log) = (
            root.join("agent.py"),
            root.join("plan.json"),
            root.join("log.jsonl"),
        );
        std::fs::write(&agent, AGENT).ok()?;
        std::fs::write(&plan_path, plan.to_string()).ok()?;
        let bin = root.join("fake-agent");
        std::fs::write(
            &bin,
            format!(
                "#!/bin/sh\nexec '{}' '{}' '{}' '{}' \"$@\"\n",
                python.display(),
                agent.display(),
                plan_path.display(),
                log.display()
            ),
        )
        .ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).ok()?;
        }
        Some(Self {
            _dir: dir,
            bin: bin.to_string_lossy().into_owned(),
            folder,
            log,
            root,
        })
    }

    pub(crate) fn on_path(&self, name: &str) -> OnPath {
        let held = super::support::paths::HOME_ENV_LOCK.lock();
        let bin_dir = self.root.join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        std::fs::copy(&self.bin, bin_dir.join(name)).unwrap();
        let path = std::env::var_os("PATH");
        let mut dirs = vec![bin_dir];
        dirs.extend(std::env::split_paths(path.as_deref().unwrap_or_default()));
        std::env::set_var("PATH", std::env::join_paths(dirs).unwrap());
        OnPath {
            _held: held,
            path,
            home: None,
        }
    }

    pub(crate) fn lines(&self) -> Vec<Value> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    pub(crate) fn argv(&self) -> Vec<String> {
        self.lines()
            .iter()
            .filter_map(|line| line.get("argv"))
            .flat_map(|argv| argv.as_array().cloned().unwrap_or_default())
            .filter_map(|arg| arg.as_str().map(str::to_string))
            .collect()
    }

    pub(crate) fn methods(&self) -> Vec<String> {
        self.lines()
            .iter()
            .filter_map(|line| line.get("method").and_then(Value::as_str))
            .map(str::to_string)
            .collect()
    }

    pub(crate) fn request(&self, method: &str) -> Option<Value> {
        self.lines()
            .into_iter()
            .find(|line| line.get("method").and_then(Value::as_str) == Some(method))
    }

    pub(crate) fn replies(&self) -> Vec<Value> {
        self.lines()
            .into_iter()
            .filter(|line| line.get("method").is_none() && line.get("id").is_some())
            .collect()
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn workspace(&self) -> &Path {
        &self.folder
    }
}

pub(crate) struct Collect(pub(crate) Mutex<Vec<String>>);

impl Emit for Collect {
    fn emit_json(&self, _name: &str, raw_json: &str) {
        self.0.lock().unwrap().push(raw_json.to_string());
    }
}

impl Collect {
    pub(crate) fn events(&self) -> Vec<Value> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter_map(|raw| serde_json::from_str::<Value>(raw).ok())
            .flat_map(|value| match value {
                Value::Array(items) => items,
                other => vec![other],
            })
            .collect()
    }

    pub(crate) fn text(&self) -> String {
        self.0.lock().unwrap().join("\n")
    }
}

pub(crate) fn core(engine: &str, run_id: &str) -> (TurnCore, Arc<ProcessRegistry>, Arc<Collect>) {
    let emitter = Arc::new(Collect(Mutex::new(Vec::new())));
    let registry = Arc::new(ProcessRegistry::default());
    registry.insert(
        run_id.to_string(),
        ChildEntry {
            child: None,
            pid: 4_000_000_123,
            run_id: run_id.to_string(),
            killed: Arc::new(AtomicBool::new(false)),
            reader_abort: Arc::new(std::sync::OnceLock::new()),
            stdin: None,
            questions: Arc::new(Mutex::new(HashMap::new())),
            plans: Arc::new(Mutex::new(HashMap::new())),
        },
    );
    let core = TurnCore {
        sink: EventSink::new(emitter.clone()),
        registry: Arc::clone(&registry),
        engine_id: engine.to_string(),
        run_id: run_id.to_string(),
        db: None,
        followup: None,
    };
    (core, registry, emitter)
}
