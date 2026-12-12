use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use protocol::{HostEvent, RunInfo, RunNote, RunState, ThreadRef};
use tokio::sync::broadcast;

use crate::clients::Clients;
use crate::journal::{Journal, Meta};
use crate::notify::Notices;

const API_SOCKET_ENV: &str = "MISTY_HOST_API";
const API_TOKEN_ENV: &str = "MISTY_HOST_TOKEN";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Scope {
    pub account: String,
    pub space: Option<String>,
    pub run_id: String,
    pub thread: Option<ThreadRef>,
    #[serde(default)]
    pub grants: Vec<(std::path::PathBuf, bool)>,
}

#[derive(Debug, Clone)]
pub(crate) struct Change {
    pub run_id: String,
    pub account: String,
    pub space: Option<String>,
    pub state: RunState,
}

pub(crate) trait RunEnded: Send + Sync {
    fn run_ended(&self, meta: &Meta);
}

pub(crate) struct Runs {
    journal: Arc<Journal>,
    clients: Arc<Clients>,
    notices: Arc<Notices>,
    api_socket: PathBuf,
    bin: Option<PathBuf>,
    tokens: Mutex<HashMap<String, Scope>>,
    changes: broadcast::Sender<Change>,
    ended: OnceLock<Arc<dyn RunEnded>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn new_token() -> String {
    use base64::Engine as _;
    let mut bytes = [0_u8; 32];
    if getrandom::fill(&mut bytes).is_err() {
        let seed = format!("{:?}{}", std::time::SystemTime::now(), std::process::id());
        bytes.copy_from_slice(&sha2::Sha256::digest(seed.as_bytes()));
    }
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

use sha2::Digest as _;

impl Runs {
    pub(crate) fn new(
        journal: Arc<Journal>,
        clients: Arc<Clients>,
        notices: Arc<Notices>,
        api_socket: PathBuf,
        bin: Option<PathBuf>,
    ) -> Arc<Self> {
        Arc::new(Self {
            journal,
            clients,
            notices,
            api_socket,
            bin,
            tokens: Mutex::new(HashMap::new()),
            changes: broadcast::channel(256).0,
            ended: OnceLock::new(),
        })
    }

    pub(crate) fn journal(&self) -> &Arc<Journal> {
        &self.journal
    }

    pub(crate) fn notices(&self) -> &Arc<Notices> {
        &self.notices
    }

    pub(crate) fn apps_attached(&self) -> bool {
        self.clients.apps() > 0
    }

    pub(crate) fn to_apps(&self, event: protocol::HostEvent) -> bool {
        if self.clients.apps() == 0 {
            return false;
        }
        self.clients.broadcast(event);
        true
    }

    pub(crate) fn on_end(&self, ended: Arc<dyn RunEnded>) {
        let _ = self.ended.set(ended);
    }

    pub(crate) fn subscribe(&self) -> broadcast::Receiver<Change> {
        self.changes.subscribe()
    }

    pub(crate) fn scope_of(&self, token: &str) -> Option<Scope> {
        if token.len() < 16 {
            return None;
        }
        lock(&self.tokens).get(token).cloned()
    }

    pub(crate) fn api_env(
        &self,
        run_id: &str,
        account: &str,
        thread: Option<&ThreadRef>,
        grants: &[(std::path::PathBuf, bool)],
        path: Option<&str>,
    ) -> Vec<(String, String)> {
        let token = {
            let mut tokens = lock(&self.tokens);
            let existing = tokens
                .iter()
                .find(|(_, scope)| scope.run_id == run_id)
                .map(|(token, _)| token.clone());
            existing.unwrap_or_else(|| {
                let token = new_token();
                tokens.insert(
                    token.clone(),
                    Scope {
                        account: account.to_owned(),
                        space: thread.map(|thread| thread.space.clone()),
                        run_id: run_id.to_owned(),
                        thread: thread.cloned(),
                        grants: grants.to_vec(),
                    },
                );
                token
            })
        };
        let mut env = vec![
            (
                API_SOCKET_ENV.to_owned(),
                self.api_socket.to_string_lossy().into_owned(),
            ),
            (API_TOKEN_ENV.to_owned(), token),
        ];
        if let Some(bin) = &self.bin {
            let separator = if cfg!(windows) { ";" } else { ":" };
            let bin = bin.to_string_lossy();
            let joined = match path.filter(|path| !path.is_empty()) {
                Some(path) => format!("{bin}{separator}{path}"),
                None => bin.into_owned(),
            };
            env.push(("PATH".to_owned(), joined));
        }
        env
    }

    fn counts(&self) -> HostEvent {
        let (running, waiting) = self.journal.counts();
        HostEvent::RunsChanged { running, waiting }
    }

    pub(crate) fn changed(&self, before: RunState, meta: &Meta) {
        if before == meta.state {
            return;
        }
        self.clients.broadcast(self.counts());
        let _ = self.changes.send(Change {
            run_id: meta.run_id.clone(),
            account: meta.account.clone(),
            space: meta.thread.as_ref().map(|thread| thread.space.clone()),
            state: meta.state,
        });
        self.notices
            .run_changed(before, meta, self.clients.apps() > 0);
        let live = matches!(meta.state, RunState::Running | RunState::Waiting);
        if !live {
            lock(&self.tokens).retain(|_, scope| scope.run_id != meta.run_id);
            if let Some(ended) = self.ended.get() {
                ended.run_ended(meta);
            }
        }
    }

    pub(crate) fn note(&self, run_id: &str, note: RunNote) -> Result<(), String> {
        let journal = self
            .journal
            .get(run_id)
            .or_else(|| self.journal.open(run_id, "", None))
            .ok_or_else(|| format!("{run_id} isn't a run"))?;
        let before = journal.meta().state;
        let meta = journal.note(note);
        self.changed(before, &meta);
        Ok(())
    }

    pub(crate) fn forget(&self, run_id: &str) {
        self.journal.forget(run_id);
    }

    pub(crate) fn list(&self) -> Vec<RunInfo> {
        self.journal.list()
    }

    pub(crate) fn live_count(&self) -> (u32, u32) {
        self.journal.counts()
    }

    pub(crate) fn meta(&self, run_id: &str) -> Option<Meta> {
        self.journal.get(run_id).map(|journal| journal.meta())
    }

    pub(crate) fn running(&self, invocation: &str) -> Option<Meta> {
        self.journal.running(invocation)
    }

    pub(crate) fn live_in_threads(&self) -> Vec<Meta> {
        self.journal
            .metas()
            .into_iter()
            .filter(|meta| {
                meta.thread.is_some()
                    && meta.forgotten_at_ms.is_none()
                    && matches!(meta.state, RunState::Running | RunState::Waiting)
            })
            .collect()
    }

    #[cfg(unix)]
    pub(crate) fn tokens(&self) -> Vec<(String, Scope)> {
        lock(&self.tokens)
            .iter()
            .map(|(token, scope)| (token.clone(), scope.clone()))
            .collect()
    }

    #[cfg(unix)]
    pub(crate) fn restore_tokens(&self, carried: Vec<(String, Scope)>) {
        let mut tokens = lock(&self.tokens);
        for (token, scope) in carried {
            if token.len() >= 16 {
                tokens.entry(token).or_insert(scope);
            }
        }
    }
}

pub(crate) fn prepare_bin(dir: &std::path::Path, program: &std::path::Path) -> Option<PathBuf> {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).ok()?;
    #[cfg(unix)]
    {
        let _ = std::fs::remove_file(bin.join("misty-agents"));
        let remote = dir.join(protocol::paths::REMOTE_DIR);
        if std::fs::create_dir_all(&remote).is_ok() {
            link(program, &remote.join("misty-agents"));
        }
        if !link(program, &bin.join("misty")) {
            return None;
        }
    }
    #[cfg(windows)]
    {
        let copy = bin.join("misty.exe");
        let _ = std::fs::remove_file(&copy);
        if std::fs::hard_link(program, &copy).is_err() {
            std::fs::copy(program, &copy).ok()?;
        }
    }
    Some(bin)
}

#[cfg(unix)]
fn link(program: &std::path::Path, at: &std::path::Path) -> bool {
    if std::fs::read_link(at).ok().as_deref() == Some(program) {
        return true;
    }
    let _ = std::fs::remove_file(at);
    std::os::unix::fs::symlink(program, at).is_ok()
}
