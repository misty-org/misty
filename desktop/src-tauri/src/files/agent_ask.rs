//! Asks the person before an agent reaches a folder they haven't answered for yet. The tool call
//! waits while a window of the run's own account shows the question, and an answer counts only from
//! such a window. Yes and no are remembered for that agent and folder (`agent_access.rs`), "only
//! this time" holds until the run ends, and no answer is not a no. Calls that ask the same thing
//! share one question, and an account sees one question at a time. After a few noes, or a few
//! questions nobody answered, a run and its workers stop asking, so an agent can't tire an answer out
//! of the person. While a question shows, Misty's screen control does nothing, so an agent can't
//! press the answer itself.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, MutexGuard, OnceLock, PoisonError,
    },
    time::Duration,
};

use ::files::Access;
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use storage::store::Store;
use tauri::{AppHandle, Runtime, Webview};
use tokio::sync::{oneshot, watch};

use super::{
    agent_access::{self, Device},
    agent_authorize::{self as authorize, shown, AgentCaller, Entry},
    agent_reach::{self as reach, Reach, Standing},
};
use crate::agents::run_control::windows;

#[path = "agent_ask_plan.rs"]
mod plan;

#[path = "agent_ask_elsewhere.rs"]
mod elsewhere;

pub(crate) use plan::{may_be_asked, ready, ready_for, ready_in_run, still_allowed, Want};

const ASKED: &str = "misty://agent-folder-question";
const CLOSED: &str = "misty://agent-folder-question-closed";
/// How long a question stays once it shows.
const WAIT: Duration = Duration::from_secs(180);
/// How many noes, and how many questions nobody answered, a run gets before it stops asking.
const NOES_MOST: usize = 3;
const UNHEARD_MOST: usize = 2;

pub(crate) const AWAY: &str = "The person wasn't there to answer, so nothing was done. This isn't \
a no. Go on with what you can do without that folder, and say at the end what you left out.";
const STOPPED: &str = "The run stopped before the person answered. Nothing was done.";
const ENOUGH: &str = "The person said no several times while you worked, so they aren't asked about \
more folders until this run is over. Nothing was done. Go on with what you may already use, and say \
at the end what you left out.";
const NOT_OPEN: &str = "That question is closed. Nothing was done.";
const MOVED: &str = "That folder was moved or renamed while the question was open, so nothing was \
opened. The agent can ask again.";

/// Who asks: one run of one agent, for the account that owns it.
#[derive(Clone, Debug)]
pub(crate) struct Asker {
    pub(crate) account: String,
    pub(crate) agent: String,
    pub(crate) chat: String,
    pub(crate) run: String,
    /// The run the person started, which this one is or works for.
    pub(crate) family: String,
    pub(crate) op: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Allow,
    Once,
    Deny,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    id: String,
    agent_id: String,
    /// The folder in a few words, from the home folder down.
    place: String,
    path: String,
    change: bool,
    computer: Option<String>,
    /// Whether "only this time" can be answered. A folder on another computer is kept there.
    once: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct About {
    account: String,
    agent: String,
    computer: Option<Device>,
    folder: PathBuf,
    access: Access,
}

struct Waiter {
    id: u64,
    run: String,
    family: String,
    tell: oneshot::Sender<Result<(), String>>,
}

struct Open {
    question: Question,
    about: About,
    identity: Option<String>,
    chat: String,
    op: String,
    waiters: Vec<Waiter>,
    shows: watch::Sender<bool>,
    /// The answer came and is being kept.
    answered: bool,
}

static OPEN: Mutex<Vec<Open>> = Mutex::new(Vec::new());

fn open() -> MutexGuard<'static, Vec<Open>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The questions of a run and its workers that the person refused, and those they never answered.
#[derive(Default)]
struct Tired {
    noes: BTreeSet<String>,
    unheard: BTreeSet<String>,
}

static TIRED: Mutex<BTreeMap<String, Tired>> = Mutex::new(BTreeMap::new());

fn tired() -> MutexGuard<'static, BTreeMap<String, Tired>> {
    TIRED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why a run and its workers may not ask any more, when that is so.
fn enough(family: &str) -> Option<&'static str> {
    let tired = tired();
    let own = tired.get(family)?;
    if own.noes.len() >= NOES_MOST {
        Some(ENOUGH)
    } else if own.unheard.len() >= UNHEARD_MOST {
        Some(AWAY)
    } else {
        None
    }
}

/// Lets go of the questions a run and its workers still have in line, once they asked enough. Each
/// call that waited closes its own question.
fn stop_asking(family: &str) {
    let Some(why) = enough(family) else {
        return;
    };
    for question in open().iter_mut().filter(|question| !question.answered) {
        let (gone, left): (Vec<_>, Vec<_>) = std::mem::take(&mut question.waiters)
            .into_iter()
            .partition(|waiter| waiter.family == family);
        question.waiters = left;
        for waiter in gone {
            let _ = waiter.tell.send(Err(why.into()));
        }
    }
}

fn unheard(family: &str, question: &str) {
    tired()
        .entry(family.to_owned())
        .or_default()
        .unheard
        .insert(question.to_owned());
    stop_asking(family);
}

/// The person answered, so they are there. A no counts once for each run that asked.
fn heard(families: &BTreeSet<String>, question: &str, answer: Answer) {
    for family in families {
        {
            let mut tired = tired();
            let own = tired.entry(family.clone()).or_default();
            own.unheard.clear();
            if answer == Answer::Deny {
                own.noes.insert(question.to_owned());
            }
        }
        stop_asking(family);
    }
}

/// Whether the person is being asked about a folder now.
pub(crate) fn asking() -> bool {
    open().iter().any(|open| *open.shows.borrow())
}

/// Screen control stops while a question shows: a click of an agent's must never land on it.
pub(crate) fn hands_off() -> Result<(), String> {
    if asking() {
        return Err(
            "The person is answering a question about a folder on this screen, so nothing was \
clicked or typed. Wait a little and try again."
                .into(),
        );
    }
    Ok(())
}

fn close_on_page<R: Runtime>(app: &AppHandle<R>, open: &Open) {
    windows::emit_to_own(
        app,
        &open.about.account,
        CLOSED,
        serde_json::json!({ "id": open.question.id }),
    );
}

/// Shows an account its oldest question, unless one shows already.
fn show_next<R: Runtime>(app: &AppHandle<R>, account: &str) {
    let question = {
        let open = open();
        let mut own = open.iter().filter(|open| open.about.account == account);
        if own.clone().any(|open| *open.shows.borrow()) {
            return;
        }
        // One that nobody waits for any more is about to close.
        let Some(next) = own.find(|open| !open.waiters.is_empty()) else {
            return;
        };
        next.shows.send_replace(true);
        next.question.clone()
    };
    windows::emit_to_own(app, account, ASKED, question);
}

/// One call's place at a question. The question closes with the last call that waits for it.
struct Waiting<'a, R: Runtime> {
    app: &'a AppHandle<R>,
    id: u64,
}

impl<R: Runtime> Drop for Waiting<'_, R> {
    fn drop(&mut self) {
        let closed = {
            let mut open = open();
            for question in open.iter_mut() {
                question.waiters.retain(|waiter| waiter.id != self.id);
            }
            let at = open
                .iter()
                .position(|question| question.waiters.is_empty() && !question.answered);
            at.map(|at| open.remove(at))
        };
        if let Some(closed) = closed {
            close_on_page(self.app, &closed);
            show_next(self.app, &closed.about.account);
        }
    }
}

fn place_of(folder: &Path) -> String {
    let home = dirs::home_dir().and_then(|home| ::files::resolve_real_path(&home).ok());
    let from = home
        .as_deref()
        .and_then(|home| folder.strip_prefix(home).ok())
        .or_else(|| folder.strip_prefix("/Volumes").ok())
        .unwrap_or(folder);
    from.components()
        .filter_map(|part| match part {
            std::path::Component::Normal(name) => Some(shown(Path::new(name))),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" › ")
}

fn note(
    connection: &rusqlite::Connection,
    who: (&str, &str, &str),
    folder: &Path,
    result: &str,
    access: Access,
) -> Result<(), String> {
    let (agent, chat, op) = who;
    authorize::record_on(
        connection,
        agent,
        chat,
        &Entry {
            grant: None,
            op,
            path: folder,
            result,
            reason: Some(authorize::doing(access)),
            content_hash: None,
            replaced: None,
            bytes: None,
        },
    )
}

fn connect(store: &Store) -> Result<rusqlite::Connection, String> {
    store
        .connect()
        .map_err(|error| format!("Misty's data couldn't be opened: {error}"))
}

static NEXT: AtomicU64 = AtomicU64::new(1);

struct Joined {
    waiter: u64,
    question: String,
    told: oneshot::Receiver<Result<(), String>>,
    showing: watch::Receiver<bool>,
    /// The call opened the question.
    first: bool,
}

/// Adds a call to the question about the same thing, or opens a new one.
fn join(asker: &Asker, about: About) -> Joined {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let (tell, told) = oneshot::channel();
    let waiter = Waiter {
        id,
        run: asker.run.clone(),
        family: asker.family.clone(),
        tell,
    };
    let mut open = open();
    if let Some(same) = open.iter_mut().find(|open| open.about == about) {
        same.waiters.push(waiter);
        return Joined {
            waiter: id,
            question: same.question.id.clone(),
            told,
            showing: same.shows.subscribe(),
            first: false,
        };
    }
    let (shows, showing) = watch::channel(false);
    let question = uuid::Uuid::new_v4().to_string();
    open.push(Open {
        question: Question {
            id: question.clone(),
            agent_id: about.agent.clone(),
            place: match &about.computer {
                None => place_of(&about.folder),
                Some(_) => elsewhere::place_of(&about.folder),
            },
            path: shown(&about.folder),
            change: about.access == Access::Write,
            computer: about.computer.as_ref().map(|device| device.name.clone()),
            once: about.computer.is_none(),
        },
        identity: about
            .computer
            .is_none()
            .then(|| agent_access::identity_of(&about.folder))
            .flatten(),
        chat: asker.chat.clone(),
        op: asker.op.clone(),
        about,
        waiters: vec![waiter],
        shows,
        answered: false,
    });
    Joined {
        waiter: id,
        question,
        told,
        showing,
        first: true,
    }
}

/// Waits for the person's answer about one folder. `settled` looks again whether they have
/// answered since the call was checked.
async fn ask<R: Runtime>(
    app: &AppHandle<R>,
    store: &Store,
    asker: &Asker,
    about: About,
    settled: impl FnOnce() -> Result<bool, String>,
) -> Result<(), String> {
    let (folder, access) = (about.folder.clone(), about.access);
    let Joined {
        waiter,
        question,
        told,
        mut showing,
        first,
    } = join(asker, about);
    let _waiting = Waiting { app, id: waiter };
    if first {
        if settled()? {
            return Ok(());
        }
        let who = (asker.agent.as_str(), asker.chat.as_str(), asker.op.as_str());
        note(&connect(store)?, who, &folder, "asked", access)?;
    }
    show_next(app, &asker.account);
    let nobody = async {
        let _ = showing.wait_for(|shows| *shows).await;
        tokio::time::sleep(WAIT).await;
    };
    tokio::select! {
        answer = told => answer.unwrap_or_else(|_| Err(STOPPED.into())),
        () = nobody => {
            unheard(&asker.family, &question);
            Err(AWAY.into())
        }
    }
}

/// A yes for a folder on another computer, on its way there.
pub(crate) struct Elsewhere {
    pub(crate) account: String,
    pub(crate) computer: Device,
    pub(crate) agent: String,
    pub(crate) folder: PathBuf,
    pub(crate) change: bool,
}

type KeepElsewhere = fn(Elsewhere) -> BoxFuture<'static, Result<(), String>>;

static KEEP_ELSEWHERE: OnceLock<KeepElsewhere> = OnceLock::new();

/// Says how a yes reaches another computer, which keeps it (`files.allow_agent`).
pub(crate) fn keep_elsewhere_with(keep: KeepElsewhere) {
    let _ = KEEP_ELSEWHERE.set(keep);
}

/// Lets an agent reach a folder, asking the person when they haven't answered for it yet.
/// `computer` names another of the owner's computers; None is this one. For another computer,
/// `folder` is the real path as that computer gave it, and the caller asks only after that computer
/// said the agent has no grant there: a yes is kept there, so it isn't known here.
pub(crate) async fn for_folder(
    caller: &AgentCaller,
    computer: Option<Device>,
    folder: &Path,
    access: Access,
) -> Result<(), String> {
    let app = caller.app()?;
    let facts = crate::agents::run_control::tool_gate::facts_of_run(app, &caller.run).await;
    let asker = Asker {
        agent: caller.agent.clone(),
        chat: caller.chat.clone(),
        run: caller.run.clone(),
        family: crate::agents::run_control::tool_gate::root_run(app, &facts).await,
        op: caller.op.clone(),
        account: facts.account,
    };
    let store = {
        use tauri::Manager;
        app.try_state::<crate::permissions::Backing>()
            .map(|backing| backing.0.clone())
            .ok_or("Misty's data isn't open yet.")?
    };
    let chat = authorize::chat_folder(caller);
    let present = windows::has_own(app, &asker.account);
    ask_for(app, &store, &asker, present, chat, computer, folder, access).await
}

#[allow(
    clippy::too_many_arguments,
    reason = "everything `for_folder` finds out about the call, so tests can say it themselves"
)]
async fn ask_for<R: Runtime>(
    app: &AppHandle<R>,
    store: &Store,
    asker: &Asker,
    present: bool,
    chat: Option<PathBuf>,
    computer: Option<Device>,
    folder: &Path,
    access: Access,
) -> Result<(), String> {
    let folder = match &computer {
        Some(_) => elsewhere::named(folder)?,
        None => authorize::resolve(folder)?,
    };
    let about = About {
        account: asker.account.clone(),
        agent: asker.agent.clone(),
        computer: computer.clone(),
        folder: folder.clone(),
        access,
    };
    let settled = || -> Result<bool, String> {
        let connection = connect(store)?;
        let Some(computer) = &computer else {
            let reach = Reach::load(&connection, &asker.agent, &asker.run, chat.clone())?;
            return match reach.standing(&folder, access) {
                Standing::Open { .. } => Ok(true),
                Standing::Closed { folder, .. } => Err(authorize::closed_text(&folder, access)),
                Standing::Outside => Ok(false),
            };
        };
        let closed = agent_access::refusals(&connection, &asker.agent, Some(&computer.id))?
            .into_iter()
            .find(|no| no.closes(access) && elsewhere::inside(&folder, &no.root));
        match closed {
            Some(no) => Err(authorize::closed_text(&no.root, access)),
            None => Ok(false),
        }
    };
    if settled()? {
        return Ok(());
    }
    match &computer {
        None => plan::may_be_asked(&folder)?,
        Some(device) if KEEP_ELSEWHERE.get().is_none() => {
            return Err(format!(
                "Misty can't give agents folders on {} yet, so the person wasn't asked. Nothing \
was done.",
                device.name
            ))
        }
        Some(_) => {}
    }
    if asker.agent.trim().is_empty() {
        return Err(
            "Misty can't tell which agent this is, so the person wasn't asked. Nothing was done."
                .into(),
        );
    }
    if !present {
        return Err(AWAY.into());
    }
    if let Some(why) = enough(&asker.family) {
        return Err(why.into());
    }
    ask(app, store, asker, about, settled).await
}

/// Keeps an answer before the calls that wait hear it, so the next one finds it.
async fn keep(store: &Store, open: &Kept, answer: Answer) -> Result<(), String> {
    let Kept {
        about,
        identity,
        chat,
        op,
    } = open;
    let connection = connect(store)?;
    let who = (about.agent.as_str(), chat.as_str(), op.as_str());
    if answer == Answer::Deny {
        note(&connection, who, &about.folder, "refused", about.access)?;
        return agent_access::refuse(
            &connection,
            &about.agent,
            about.computer.as_ref(),
            &about.folder,
            about.access,
        );
    }
    if let Some(computer) = &about.computer {
        if answer == Answer::Once {
            return Err("A folder on another computer can't be allowed for one time.".into());
        }
        let keep = KEEP_ELSEWHERE
            .get()
            .ok_or("That computer can't be reached now. Nothing was opened.")?;
        drop(connection);
        keep(Elsewhere {
            account: about.account.clone(),
            computer: computer.clone(),
            agent: about.agent.clone(),
            folder: about.folder.clone(),
            change: about.access == Access::Write,
        })
        .await?;
        let connection = connect(store)?;
        return note(&connection, who, &about.folder, "allowed", about.access);
    }
    // The folder that was asked about has to be the one that is there now.
    if ::files::disk::agent_finds_folder(&about.folder)
        .ok()
        .flatten()
        != Some(true)
        || authorize::resolve(&about.folder)? != about.folder
        || agent_access::identity_of(&about.folder) != *identity
    {
        return Err(MOVED.into());
    }
    if answer == Answer::Allow {
        agent_access::allow(&connection, &about.agent, &about.folder, about.access)?;
    }
    ::files::allow_shared_folder(&about.folder, Access::Write);
    note(&connection, who, &about.folder, "allowed", about.access)
}

struct Kept {
    about: About,
    identity: Option<String>,
    chat: String,
    op: String,
}

async fn answer<R: Runtime>(
    app: &AppHandle<R>,
    store: &Store,
    account: &str,
    id: &str,
    answer: Answer,
) -> Result<(), String> {
    let kept = {
        let mut open = open();
        let asked = open
            .iter_mut()
            .find(|open| {
                open.question.id == id
                    && open.about.account == account
                    && *open.shows.borrow()
                    && !open.answered
            })
            .ok_or(NOT_OPEN)?;
        asked.answered = true;
        Kept {
            about: asked.about.clone(),
            identity: asked.identity.clone(),
            chat: asked.chat.clone(),
            op: asked.op.clone(),
        }
    };
    let result = keep(store, &kept, answer).await;
    let done = {
        let mut open = open();
        let at = open.iter().position(|open| open.question.id == id);
        let done = at.map(|at| open.remove(at));
        if let Some(done) = done.as_ref().filter(|_| result.is_ok()) {
            for waiter in done.waiters.iter().filter(|_| answer == Answer::Once) {
                let About {
                    agent,
                    folder,
                    access,
                    ..
                } = &kept.about;
                reach::allow_once(&waiter.run, agent, folder, *access);
            }
        }
        done
    };
    if let Some(done) = done {
        close_on_page(app, &done);
        if result.is_ok() {
            let families: BTreeSet<String> = done
                .waiters
                .iter()
                .map(|waiter| waiter.family.clone())
                .collect();
            heard(&families, id, answer);
        }
        for waiter in done.waiters {
            let _ = waiter.tell.send(match (&result, answer) {
                (Err(error), _) => Err(error.clone()),
                (Ok(()), Answer::Deny) => Err(authorize::closed_text(
                    &kept.about.folder,
                    kept.about.access,
                )),
                (Ok(()), _) => Ok(()),
            });
        }
    }
    show_next(app, account);
    result
}

/// The run stopped or ended: its questions close, and what it could use only this time is over.
pub(crate) fn run_over(run: &str) {
    for question in open().iter_mut() {
        // A call hears that its run stopped when its sender goes, and closes the question itself.
        question.waiters.retain(|waiter| waiter.run != run);
    }
    // Only now can no answer give the run anything more.
    reach::end_once(run);
    tired().remove(run);
}

fn own_account(webview: &Webview) -> Result<String, String> {
    super::person_window(webview)?;
    windows::account_of_window(webview.label())
        .ok_or_else(|| "Misty doesn't know yet whose window this is. Try again.".to_owned())
}

#[tauri::command]
pub async fn agent_folder_answer(
    app: AppHandle,
    webview: Webview,
    backing: tauri::State<'_, crate::permissions::Backing>,
    id: String,
    said: Answer,
) -> Result<(), String> {
    let account = own_account(&webview)?;
    let store = backing.0.clone();
    answer(&app, &store, &account, &id, said).await
}

/// The question that shows now, for a window that opened after it was asked.
#[tauri::command]
pub fn agent_folder_question(webview: Webview) -> Result<Option<Question>, String> {
    let account = own_account(&webview)?;
    Ok(showing(&account))
}

/// Sends a window that opened or changed its account the question that waits for it.
pub(crate) fn show_in<R: Runtime>(webview: &Webview<R>, account: &str) {
    use tauri::Emitter;
    if account.is_empty() {
        return;
    }
    if let Some(question) = showing(account) {
        let _ = webview.emit_to(webview.label(), ASKED, question);
    }
}

fn showing(account: &str) -> Option<Question> {
    open()
        .iter()
        .find(|open| open.about.account == account && *open.shows.borrow() && !open.answered)
        .map(|open| open.question.clone())
}

#[cfg(all(test, unix))]
#[path = "agent_ask_tests.rs"]
mod tests;
