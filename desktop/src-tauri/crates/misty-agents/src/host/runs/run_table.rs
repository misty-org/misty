use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use misty_core::protocol::{HostError, HostEvent, RunState};

use crate::host::clients::Clients;
use crate::host::notify::Notices;
use crate::host::runs::journal::{Journal, Meta, RunNote};

const API_SOCKET_ENV: &str = "MISTY_HOST_API";
const API_TOKEN_ENV: &str = "MISTY_HOST_TOKEN";
/// Where the app's own `misty` is. Only agents that use Misty through it get this.
pub(crate) const APP_COMMAND_ENV: &str = "MISTY_APP_COMMAND";
/// Carries the chat's token for Misty's tools to where its program is started. The program itself never gets it.
pub(crate) const TOOLS_ENV: &str = "MISTY_TOOLS";

const SHELL_FILE: &str = "agent-shell.sh";
/// The person's own file of that kind, which still counts.
pub(crate) const THEIR_SHELL_FILE_ENV: &str = "MISTY_THEIR_ENV_FILE";
/// A person's shell start-up files can put another `misty` first. In an agent's chat this one is meant.
#[cfg(unix)]
const SHELL_TEXT: &str = r#"if [ -n "$MISTY_THEIR_ENV_FILE" ] && [ -f "$MISTY_THEIR_ENV_FILE" ]; then . "$MISTY_THEIR_ENV_FILE"; fi
if [ -n "$MISTY_APP_COMMAND" ]; then export PATH="${MISTY_APP_COMMAND%/*}:$PATH"; fi
"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Scope {
    pub account: String,
    pub run_id: String,
    pub is_bot: bool,
    /// The chat's token for Misty's tools, when its agent uses them through the `misty` command.
    pub tools: String,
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
    ended: OnceLock<Arc<dyn RunEnded>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Without good random numbers there is no token, and the program doesn't start. One made of anything else could be
/// guessed.
fn new_token() -> Result<String, HostError> {
    use base64::Engine as _;
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|error| HostError::Failed(format!("no random numbers: {error}")))?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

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
            ended: OnceLock::new(),
        })
    }

    pub(crate) fn journal(&self) -> &Arc<Journal> {
        &self.journal
    }

    pub(crate) fn notices(&self) -> &Arc<Notices> {
        &self.notices
    }

    pub(crate) fn scope_of(&self, token: &str) -> Option<Scope> {
        if token.len() < 16 {
            return None;
        }
        lock(&self.tokens).get(token).cloned()
    }

    /// Whether agents here can use the `misty` command.
    pub(crate) fn has_command(&self) -> bool {
        self.bin.is_some()
    }

    /// The file Claude Code reads before each command.
    pub(crate) fn shell_file(&self) -> Option<PathBuf> {
        let file = self.bin.as_ref()?.parent()?.join(SHELL_FILE);
        file.is_file().then_some(file)
    }

    pub(crate) fn api_env(
        &self,
        run_id: &str,
        account: &str,
        path: Option<&str>,
        tools: &str,
    ) -> Result<Vec<(String, String)>, HostError> {
        self.api_env_with_kind(run_id, account, path, false, tools)
    }

    pub(crate) fn api_env_for_bot(
        &self,
        run_id: &str,
        account: &str,
        path: Option<&str>,
    ) -> Result<Vec<(String, String)>, HostError> {
        self.api_env_with_kind(run_id, account, path, true, "")
    }

    fn api_env_with_kind(
        &self,
        run_id: &str,
        account: &str,
        path: Option<&str>,
        is_bot: bool,
        tools: &str,
    ) -> Result<Vec<(String, String)>, HostError> {
        let token = {
            let mut tokens = lock(&self.tokens);
            let existing = tokens
                .iter()
                .find(|(_, scope)| scope.run_id == run_id)
                .map(|(token, _)| token.clone());
            match existing {
                Some(token) => token,
                None => {
                    let token = new_token()?;
                    let scope = Scope {
                        account: account.to_owned(),
                        run_id: run_id.to_owned(),
                        is_bot,
                        tools: tools.to_owned(),
                    };
                    tokens.insert(token.clone(), scope);
                    token
                }
            }
        };
        let mut env = vec![
            (
                API_SOCKET_ENV.to_owned(),
                self.api_socket.to_string_lossy().into_owned(),
            ),
            (API_TOKEN_ENV.to_owned(), token),
        ];
        if let Some(bin) = self.bin.as_ref().filter(|_| !tools.is_empty()) {
            let name = if cfg!(windows) { "misty.exe" } else { "misty" };
            let command = bin.join(name).to_string_lossy().into_owned();
            env.push((APP_COMMAND_ENV.to_owned(), command));
        }
        if let Some(bin) = &self.bin {
            let separator = if cfg!(windows) { ";" } else { ":" };
            let bin = bin.to_string_lossy();
            let joined = match path.filter(|path| !path.is_empty()) {
                Some(path) => format!("{bin}{separator}{path}"),
                None => bin.into_owned(),
            };
            env.push(("PATH".to_owned(), joined));
        }
        Ok(env)
    }

    pub(crate) fn revoke_all_bot_tokens(&self) -> usize {
        let mut tokens = lock(&self.tokens);
        let before = tokens.len();
        tokens.retain(|_, scope| !scope.is_bot);
        before.saturating_sub(tokens.len())
    }

    pub(crate) fn counts(&self) -> HostEvent {
        let (running, waiting) = self.journal.counts();
        HostEvent::RunsChanged { running, waiting }
    }

    pub(crate) fn changed(&self, before: RunState, meta: &Meta) {
        if before == meta.state {
            return;
        }
        self.clients.broadcast(self.counts());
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
            .or_else(|| self.journal.open(run_id, ""))
            .ok_or_else(|| format!("{run_id} isn't a run"))?;
        let before = journal.meta().state;
        let meta = journal.note(note);
        self.changed(before, &meta);
        Ok(())
    }

    /// Every run that is remembered, the oldest first.
    pub(crate) fn list(&self) -> Vec<Meta> {
        self.journal.list()
    }

    pub(crate) fn live_count(&self) -> (u32, u32) {
        self.journal.counts()
    }
}

pub(crate) fn prepare_bin(dir: &std::path::Path, program: &std::path::Path) -> Option<PathBuf> {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).ok()?;
    #[cfg(unix)]
    {
        let _ = std::fs::remove_file(bin.join("misty-agents"));
        let remote = dir.join(misty_core::protocol::paths::REMOTE_DIR);
        if std::fs::create_dir_all(&remote).is_ok() {
            link(program, &remote.join("misty-agents"));
        }
        if !link(program, &bin.join("misty")) {
            return None;
        }
        let _ = std::fs::write(dir.join(SHELL_FILE), SHELL_TEXT);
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
    // On a server, the program itself is kept there, and a link would replace it.
    let itself = std::fs::canonicalize(at)
        .is_ok_and(|there| std::fs::canonicalize(program).is_ok_and(|program| program == there));
    if itself {
        return true;
    }
    let _ = std::fs::remove_file(at);
    std::os::unix::fs::symlink(program, at).is_ok()
}

#[cfg(all(test, unix))]
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
mod tests {
    use super::*;

    #[test]
    fn a_program_kept_where_its_link_goes_stays_a_program() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("misty-agents");
        std::fs::write(&program, "program").unwrap();
        assert!(link(&program, &program));
        assert!(!program.is_symlink());
        assert_eq!(std::fs::read_to_string(&program).unwrap(), "program");
        // Anywhere else it is a link, which follows the program when that moves.
        let elsewhere = folder.path().join("misty");
        assert!(link(&program, &elsewhere) && link(&program, &elsewhere));
        assert_eq!(std::fs::read_link(&elsewhere).unwrap(), program);
        let moved = folder.path().join("newer");
        std::fs::write(&moved, "newer").unwrap();
        assert!(link(&moved, &elsewhere));
        assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "newer");
    }
}
