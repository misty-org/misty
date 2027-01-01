//! An agent the person started themselves, in a program other than Misty. It may use Misty once the person let in agents
//! in its folder, and is held to the same permit as any other from then on.
//!
//! As in `person`, everything about it comes from the system and nothing from what it says.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use misty_core::protocol::agent_runs::AgentRun;
use serde_json::json;

use super::{lock, Commands, Said, Typed, FAILED, REFUSED};
use crate::host::mcp::mcp_server::{InternalApprovalOutcome, OwnerQuestion, Patience, OUTSIDE};
use crate::host::terminal::detect::{agent_label, identify_agent};
use crate::permits::person::{now, OutsideFolder, PermitFile};
use crate::permits::StartedBy;

/// Its run ends when it did nothing with Misty for this long. Its next command begins another.
const IDLE: Duration = Duration::from_secs(10 * 60);
const LOOK: Duration = Duration::from_secs(5);
/// How long its first command waits for the person.
const WAIT: Duration = Duration::from_secs(30 * 60);

/// Which process it is. The system gives a number out again, so the time it began belongs to it.
type Process = (u32, u64);

/// Given out only by `check`.
#[derive(Debug, Clone)]
pub(crate) struct Agent {
    process: Process,
    provider: &'static str,
    folder: PathBuf,
}

/// A program above the command, as the system names it.
#[derive(Debug, Clone, Default)]
struct Above {
    pid: u32,
    /// The agent it is, if it is one.
    agent: Option<&'static str>,
    name: String,
    /// It is one of Misty's own.
    is_misty: bool,
    /// It is a program with windows, such as a terminal or an editor.
    is_app: bool,
}

/// The agent nearest to the command. One that Misty started has its chat for this, so it isn't taken for one from
/// outside. Neither is one that left the program it was started in, because Misty could have started that.
fn nearest(above: &[Option<Above>]) -> Option<&Above> {
    let all: Option<Vec<&Above>> = above.iter().map(Option::as_ref).collect();
    let all = all?;
    let first = all.last()?;
    if all.iter().any(|one| one.is_misty) || !first.is_app {
        return None;
    }
    all.into_iter().find(|one| one.agent.is_some())
}

/// The agent that asks, or none when it isn't one from outside.
#[cfg(unix)]
pub(crate) fn check(stream: &crate::host::terminal::ipc::LocalStream) -> Option<Agent> {
    use crate::host::remote::peer::{self, PeerPolicy};
    use crate::host::sign_in::guard::{parent_of, program_of, started_by_misty};
    use crate::host::terminal::platform::process_start_token;

    const MOST: usize = 24;

    let policy = PeerPolicy::for_this_program().ok()?;
    let peer = peer::check(stream, &policy).ok()?;
    let pid = peer.pid?;
    let exe = misty_core::files::fs::canonicalize(&peer.exe).unwrap_or(peer.exe);
    // What its own program locked in stays locked in.
    if exe != policy.agents_exe || super::person::is_sandboxed(pid) || started_by_misty(pid) {
        return None;
    }
    let mut above = Vec::new();
    let mut at = pid;
    loop {
        match parent_of(at)? {
            0 | 1 => break,
            parent => at = parent,
        }
        if above.len() >= MOST {
            return None;
        }
        above.push(program_of(at).map(|program| looked_at(at, &program)));
    }
    let agent = nearest(&above)?;
    let folder = folder_of(agent.pid)?;
    Some(Agent {
        process: (agent.pid, process_start_token(agent.pid)?),
        provider: agent.agent?,
        folder: misty_core::files::fs::canonicalize(&folder).ok()?,
    })
}

#[cfg(not(unix))]
pub(crate) fn check(_stream: &crate::host::terminal::ipc::LocalStream) -> Option<Agent> {
    None
}

#[cfg(unix)]
fn looked_at(pid: u32, program: &Path) -> Above {
    let name = program
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let in_bundle = program.to_string_lossy().contains(".app/Contents/");
    // An agent's program is often called after its version, or is run by another program.
    let called = crate::host::terminal::platform::process_argv(pid).unwrap_or_default();
    let names = called
        .iter()
        .take(2)
        .filter_map(|word| Path::new(word).file_name()?.to_str())
        .map(|word| word.split('.').next().unwrap_or(word));
    let agent = std::iter::once(name.as_str())
        .chain(names)
        .find_map(identify_agent)
        .filter(|_| !in_bundle || !name.starts_with(char::is_uppercase))
        .map(agent_label);
    Above {
        pid,
        agent,
        is_misty: name.to_lowercase().starts_with("misty"),
        is_app: super::person::is_terminal(&name)
            || if cfg!(target_os = "macos") {
                in_bundle && agent.is_none()
            } else {
                agent.is_none() && !super::person::acts_for_others(&name)
            },
        name,
    }
}

#[cfg(target_os = "macos")]
fn folder_of(pid: u32) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt as _;
    // SAFETY: the struct is plain numbers and bytes, for which zero is a value.
    let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
    // SAFETY: the call writes at most `size` bytes into the live struct.
    let read = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            (&raw mut info).cast(),
            size,
        )
    };
    if read != size {
        return None;
    }
    let path: Vec<u8> = info
        .pvi_cdir
        .vip_path
        .as_flattened()
        .iter()
        .map(|byte| *byte as u8)
        .take_while(|byte| *byte != 0)
        .collect();
    let path = PathBuf::from(std::ffi::OsStr::from_bytes(&path));
    path.is_absolute().then_some(path)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn folder_of(pid: u32) -> Option<PathBuf> {
    misty_core::files::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

/// What Misty keeps about one while it works here.
#[derive(Clone)]
struct Run {
    token: String,
    id: String,
    last: Instant,
    /// Held by each of its commands that still runs.
    busy: Arc<()>,
}

#[derive(Default)]
pub(super) struct Outside {
    runs: Mutex<HashMap<Process, Run>>,
    /// Those the person said no to, or stopped. They aren't asked about again.
    over: Mutex<HashSet<Process>>,
    /// One question at a time, so several commands at once ask only once.
    asking: tokio::sync::Mutex<()>,
}

const STOPPED: &str =
    "The person doesn't let this agent use Misty. Don't try again; go on without Misty.";

impl Commands {
    /// Runs a command of an agent from outside.
    pub(crate) fn run_for_outside(
        self: &Arc<Self>,
        agent: &Agent,
        typed: Typed,
        listens: impl FnMut() -> bool,
    ) -> Said {
        if lock(&self.outside.over).contains(&agent.process) {
            return Said::no(REFUSED, STOPPED);
        }
        let run = match self.runtime.block_on(self.outside_run(agent)) {
            Ok(run) => run,
            Err(said) => return said,
        };
        self.run_as(
            &run.token,
            run.id.clone(),
            typed,
            Some(agent.clone()),
            listens,
        )
    }

    async fn outside_run(self: &Arc<Self>, agent: &Agent) -> Result<Run, Said> {
        let closing = || Said::no(FAILED, "Misty is closing.");
        let server = self.server.upgrade().ok_or_else(closing)?;
        let _one = self.outside.asking.lock().await;
        let known = lock(&self.outside.runs).get_mut(&agent.process).map(|run| {
            run.last = Instant::now();
            run.clone()
        });
        if let Some(run) = known {
            let goes_on = server
                .run_config(&run.token)
                .is_some_and(|config| config.job_id == run.id);
            if goes_on {
                return Ok(run);
            }
            // Only the person ends it while it is still known here.
            lock(&self.outside.runs).remove(&agent.process);
            lock(&self.outside.over).insert(agent.process);
            return Err(Said::no(REFUSED, STOPPED));
        }
        let control = server.control_opt().ok_or_else(closing)?;
        let account = control.account_id();
        if account.is_empty() {
            return Err(Said::no(
                FAILED,
                "Nobody is signed in to Misty on this computer. Open Misty and sign in.",
            ));
        }
        let (pid, began) = agent.process;
        let asks_for = AgentRun {
            run_id: crate::host::remote::remote_control::random_id("run_"),
            account: account.clone(),
            session_id: format!("{OUTSIDE}{pid}_{began}"),
            title: format!("{} outside Misty", agent.provider),
            engine: agent.provider.to_owned(),
            mode: "bypass".to_owned(),
            folder: Some(agent.folder.clone()),
            browser: true,
            ..AgentRun::default()
        };
        let begun = control
            .start_chat_run(&asks_for, &account, StartedBy::Person, None, None, false)
            .await
            .map_err(|(_, why)| Said::no(FAILED, why))?;
        let run = Run {
            token: begun.mcp_token,
            id: begun.run_id,
            last: Instant::now(),
            busy: Arc::default(),
        };
        lock(&self.outside.runs).insert(agent.process, run.clone());
        self.end_when_over(agent.process, run.id.clone());
        Ok(run)
    }

    /// Ends the run once its agent is gone or has no more use for Misty.
    fn end_when_over(self: &Arc<Self>, process: Process, id: String) {
        let me = Arc::downgrade(self);
        self.runtime.spawn(async move {
            loop {
                tokio::time::sleep(LOOK).await;
                let Some(me) = me.upgrade() else { return };
                let gone = crate::host::terminal::platform::process_start_token(process.0)
                    != Some(process.1);
                {
                    let mut runs = lock(&me.outside.runs);
                    let Some(run) = runs.get_mut(&process).filter(|run| run.id == id) else {
                        return;
                    };
                    if Arc::strong_count(&run.busy) > 1 {
                        run.last = Instant::now();
                    }
                    if !gone && run.last.elapsed() < IDLE {
                        continue;
                    }
                    runs.remove(&process);
                }
                if gone {
                    lock(&me.outside.over).remove(&process);
                }
                if let Some(control) = me.server.upgrade().and_then(|server| server.control_opt()) {
                    control.finish_agent_run(&id, "done", (0, 0)).await;
                }
                return;
            }
        });
    }

    pub(super) fn busy_outside(&self, agent: &Agent) -> Option<Arc<()>> {
        let runs = lock(&self.outside.runs);
        runs.get(&agent.process).map(|run| Arc::clone(&run.busy))
    }

    /// Asks the person about its folder, unless they let it in already.
    pub(super) async fn let_in(&self, token: &str, agent: &Agent) -> Result<(), Said> {
        let permit = PermitFile::default();
        let is_in = || permit.read_or_ask().lets_in(&agent.folder);
        if is_in() {
            return Ok(());
        }
        let _one = self.outside.asking.lock().await;
        if is_in() {
            return Ok(());
        }
        if lock(&self.outside.over).contains(&agent.process) {
            return Err(Said::no(REFUSED, STOPPED));
        }
        let Some((server, config)) = self
            .server
            .upgrade()
            .and_then(|server| server.run_config(token).map(|config| (server, config)))
        else {
            return Err(Said::no(FAILED, super::CHAT_OVER));
        };
        server.has_answer(token).await;
        let folder = agent.folder.to_string_lossy().into_owned();
        let question = OwnerQuestion {
            kind: "approval".into(),
            action: "agents.outside".into(),
            summary: format!(
                "Let agents you start in {folder} outside Misty use Misty, under your permit?"
            ),
            details: json!({ "Agent": agent.provider, "Folder": folder }),
            ..OwnerQuestion::default()
        };
        let patience = Patience {
            wait: WAIT,
            later: None,
        };
        let id = crate::host::remote::remote_control::random_id("qcall_");
        match server
            .ask_owner_internal(&config, &id, &question, patience)
            .await
        {
            InternalApprovalOutcome::AllowedOnce(_)
            | InternalApprovalOutcome::AllowedRun(_)
            | InternalApprovalOutcome::AllowedAlways(_) => {
                let kept = permit.change(|permit| {
                    permit.outside.push(OutsideFolder { folder, since: now() });
                });
                kept.map_err(|why| {
                    Said::no(FAILED, format!("The person's yes couldn't be kept: {why}"))
                })
            }
            InternalApprovalOutcome::Refused(_) => {
                lock(&self.outside.over).insert(agent.process);
                Err(Said::no(REFUSED, STOPPED))
            }
            InternalApprovalOutcome::TimedOut { .. } | InternalApprovalOutcome::Cancelled => {
                Err(Said::no(
                    REFUSED,
                    "The person didn't answer whether you may use Misty. Go on without it, or try again later.",
                ))
            }
            InternalApprovalOutcome::Unavailable(why) => Err(Said::no(
                FAILED,
                format!("The person can't be asked whether you may use Misty right now ({why})."),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(name: &str) -> Option<Above> {
        Some(Above {
            pid: 7,
            agent: identify_agent(name).map(agent_label),
            is_misty: name.starts_with("misty"),
            is_app: super::super::person::is_terminal(name) || name == "Cursor Helper",
            name: name.to_owned(),
        })
    }

    fn found(above: &[&str]) -> Option<&'static str> {
        let above: Vec<_> = above.iter().map(|name| one(name)).collect();
        nearest(&above).and_then(|one| one.agent)
    }

    #[test]
    fn an_agent_in_a_persons_own_window_is_found() {
        for (above, agent) in [
            (&["zsh", "claude", "zsh", "login", "Terminal"][..], "claude"),
            (&["bash", "make", "codex", "node", "zsh", "iTerm2"], "codex"),
            (&["claude", "zsh", "Cursor Helper"], "claude"),
            // The one that runs the command, not the one that started it.
            (&["codex", "claude", "zsh", "Terminal"], "codex"),
        ] {
            assert_eq!(found(above), Some(agent), "{above:?}");
        }
    }

    #[test]
    fn nothing_of_misty_passes_for_one_from_outside() {
        for above in [
            &["zsh", "claude", "misty-agents"][..],
            &["zsh", "claude", "zsh", "misty-desktop", "Terminal"],
            // It left what started it.
            &["zsh", "claude"],
            &["claude", "zsh"],
            // No agent at all.
            &["zsh", "login", "Terminal"],
            &[],
        ] {
            assert_eq!(found(above), None, "{above:?}");
        }
        let unread = [one("claude"), None, one("Terminal")];
        assert!(nearest(&unread).is_none());
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn the_system_says_where_a_process_works() {
        let here = std::env::current_dir().unwrap();
        assert_eq!(folder_of(std::process::id()), Some(here));
        assert_eq!(folder_of(u32::MAX), None);
    }
}
