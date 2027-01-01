//! Threads and their tickets: everything an agent does on this computer goes through here. A ticket is saved in the
//! queue first (`store`), a worker takes it and owns it to its end (`worker`), the permission wall says whether it may
//! run (`wall`), and the runner keeps the real agent program (`runner`).

mod bot_agents;
pub(in crate::host) mod bot_questions;
mod elsewhere;
mod far_results;
mod jobs;
mod messages;
mod native;
mod replay;
mod runner;
mod shared_messages;
mod shared_questions;
mod shared_turn;
mod shared_workspaces;
mod start;
mod store;
mod switching;
#[cfg(all(test, unix))]
pub(crate) mod tests;
mod ticket;
mod tools;
mod transcript;
mod wall;
mod worker;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use misty_core::clock::now_ms;
use misty_core::protocol::agent_runs::{AgentRun, ChatAgent};
use misty_core::protocol::{HostError, HostEvent, Reply};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot, Notify, Semaphore};

pub(crate) use self::bot_agents::{sources_from_far, FarTask, StartedFor};
pub(crate) use self::elsewhere::{Sent, OVER_SSH};
use self::runner::Runner;
pub(crate) use self::runner::RUNNER_CLIENT;
use self::store::TicketStore;
use self::ticket::{Setup, Work, WrittenBy};
pub(crate) use self::ticket::{State, Ticket, WritingAgent};
use self::worker::{Tell, TurnNow};
use crate::engine::harness::RequestAnswer;
use crate::engine::items::Attachment;
use crate::engine::turn_runner::StopOutcome;
use crate::host::clients::Clients;
use crate::host::remote::remote_control::{computer_name, JobEnd, RemoteControl};
use crate::host::runs::agent_runs::Handed;
use crate::host::runs::engines::Engines;
use crate::host::runs::wakes::WakeEvent;

/// How many tickets are worked on at once. One that waits for the person doesn't count.
const WORKERS: usize = 8;
/// More places that only Bots get, so chats that are busy don't hold them up.
const BOT_WORKERS: usize = 4;
/// An agent that doesn't answer a stop is ended after this.
const FORCE_STOP_AFTER: Duration = Duration::from_secs(60);
const LONGEST_TEXT: usize = 2_000_000;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) struct Threads {
    runner: Arc<Runner>,
    store: Mutex<Option<Arc<TicketStore>>>,
    /// The host's own database. It holds the threads on a computer that has no app, such as a server.
    without_app: PathBuf,
    workers: Arc<Semaphore>,
    bot_workers: Arc<Semaphore>,
    /// Something changed in the queue.
    poked: Notify,
    /// Tickets whose start is being made. A stop doesn't wait for it.
    preparing: Mutex<HashMap<String, oneshot::Sender<()>>>,
    /// Where the person was when they sent a message that hasn't started yet. It is private, so it is never saved.
    on_pages: Mutex<HashMap<String, Value>>,
    /// The worker of each ticket that is being worked on.
    working: Mutex<HashMap<String, mpsc::UnboundedSender<Tell>>>,
    /// Tickets that were stopped while they were being started.
    stopped: Mutex<HashSet<String>>,
    /// Tickets whose agent couldn't be told what it had missed.
    unseen: Mutex<HashSet<String>>,
    /// Tickets whose agent doesn't answer a stop.
    unresponsive: Mutex<HashSet<String>>,
    /// Runs that wait in a tool call for the agents they started.
    waits: Mutex<HashMap<String, usize>>,
    /// Questions to Bots, and jobs of workflows, whose asker listens for the answer.
    heard: Mutex<HashSet<String>>,
    /// A ticket changed. Whoever waits for one looks again.
    changed: Notify,
    worktrees: crate::host::projects::git::Worktrees,
    shared: shared_workspaces::SharedWorkspaces,
    /// The look at what an earlier start left behind is over, so a test can go on.
    #[cfg(test)]
    looked: Notify,
}

/// A test never opens the threads of whoever runs it.
fn app_database() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    crate::recall::app_database()
}

impl Threads {
    pub(crate) fn new(
        engines: Arc<Engines>,
        clients: &Clients,
        runtime: tokio::runtime::Handle,
        host_dir: &Path,
    ) -> Arc<Self> {
        Arc::new(Self {
            runner: Runner::new(engines, clients, runtime),
            store: Mutex::default(),
            without_app: host_dir.join("misty.db"),
            workers: Arc::new(Semaphore::new(WORKERS)),
            bot_workers: Arc::new(Semaphore::new(BOT_WORKERS)),
            poked: Notify::new(),
            preparing: Mutex::default(),
            on_pages: Mutex::default(),
            working: Mutex::default(),
            stopped: Mutex::default(),
            unseen: Mutex::default(),
            unresponsive: Mutex::default(),
            waits: Mutex::default(),
            heard: Mutex::default(),
            changed: Notify::new(),
            worktrees: crate::host::projects::git::Worktrees::default(),
            shared: shared_workspaces::SharedWorkspaces::default(),
            #[cfg(test)]
            looked: Notify::new(),
        })
    }

    /// The threads are in the app's own database. A computer without the app keeps them in the host's, until the app is
    /// there.
    fn store(&self) -> Result<Arc<TicketStore>, String> {
        let mut kept = lock(&self.store);
        if let Some(store) = kept.as_ref() {
            if !store.is_at(&self.without_app) || app_database().is_none() {
                return Ok(store.clone());
            }
        }
        let path = app_database().unwrap_or_else(|| self.without_app.clone());
        // What a start is made from is in the same place.
        #[cfg(not(test))]
        crate::starts::kept::open(&misty_core::storage::store::Store::at(&path));
        let store = Arc::new(TicketStore::make(path)?);
        *kept = Some(store.clone());
        Ok(store)
    }

    fn poke(&self) {
        self.poked.notify_one();
    }

    /// Somebody else has all the workers, until they are given back.
    #[cfg(test)]
    fn lose_workers(&self, runtime: &tokio::runtime::Runtime) {
        for (workers, all) in [(&self.workers, WORKERS), (&self.bot_workers, BOT_WORKERS)] {
            let all = workers.clone().acquire_many_owned(all.try_into().unwrap());
            std::mem::forget(runtime.block_on(all).unwrap());
        }
    }

    #[cfg(test)]
    fn give_workers(&self) {
        self.workers.add_permits(WORKERS);
        self.bot_workers.add_permits(BOT_WORKERS);
        self.poke();
    }

    /// Stops a ticket whose agent has nothing to do yet.
    fn stop_start(&self, id: &str) {
        lock(&self.stopped).insert(id.to_owned());
        if let Some(stop) = lock(&self.preparing).remove(id) {
            let _ = stop.send(());
        }
    }
}

/// What the app asks. Nobody else may.
#[derive(Debug, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
enum Ask {
    /// The person sends something.
    Submit(Box<Submit>),
    /// Everything that isn't over, of one thread or of all.
    Open {
        #[serde(default)]
        thread: Option<String>,
    },
    /// Changes a message that still waits.
    Change {
        id: String,
        shown: String,
        text: String,
        #[serde(default)]
        request: Value,
    },
    Remove {
        id: String,
    },
    Order {
        thread: String,
        ids: Vec<String>,
    },
    Hold {
        thread: String,
        held: bool,
    },
    Stop {
        id: String,
        #[serde(default)]
        force: bool,
    },
    /// Adds something to what the agent is doing. Answered with false when it can't take it now.
    Steer {
        id: String,
        text: String,
        message: String,
        #[serde(default)]
        skills: Vec<(String, String)>,
    },
    Answer {
        id: String,
        request: String,
        answer: RequestAnswer,
    },
    /// Whether the agent may do what it asked for at its gate.
    Verdict {
        id: String,
        number: u64,
        verdict: Value,
    },
    Call {
        id: String,
        call: Value,
    },
    /// The person changed how a thread's agent works. What goes on by itself goes by it too.
    Settings {
        thread: String,
        run: AgentRun,
        request: Value,
    },
    /// A turn as it is right now.
    Turn {
        id: String,
    },
    Agents {
        thread: String,
    },
    /// Ends the programs that do nothing, of one thread before its session is changed, or of all.
    Rest {
        #[serde(default)]
        thread: Option<String>,
    },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Submit {
    id: String,
    account: String,
    thread: String,
    engine: String,
    folder: String,
    shown: String,
    text: String,
    #[serde(default)]
    attachments: Vec<Attachment>,
    #[serde(default)]
    files: Value,
    #[serde(default)]
    run: AgentRun,
    #[serde(default)]
    request: Value,
    /// The page that is open beside the chat.
    #[serde(default)]
    on_page: Value,
    #[serde(default)]
    needs: Vec<String>,
    #[serde(default)]
    in_front: bool,
    #[serde(default)]
    held: bool,
    /// A workflow of the person's own sent it, and not the person.
    #[serde(default)]
    by_workflow: bool,
}

/// The same request with another text, for a ticket nobody pressed send for.
fn again(request: &Value, text: &str) -> Value {
    if !request.is_object() {
        return Value::Null;
    }
    let mut request = request.clone();
    request["prompt"] = json!(text);
    request["attachments"] = json!([]);
    if let Some(all) = request.as_object_mut() {
        all.remove("on_page");
        all.remove("resumed_from");
        if all.contains_key("fresh") {
            all.insert("fresh".to_owned(), json!(false));
        }
    }
    if request["engine"].is_object() {
        request["engine"]["fresh"] = json!(false);
    }
    request
}

fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && !id.contains(|c: char| c.is_control() || c.is_whitespace() || c == '+')
}

impl RemoteControl {
    /// The person whose threads these are. Without one nothing runs.
    fn threads_account(&self) -> String {
        self.account_id()
    }

    /// Tells every open window, and says whether there is one.
    fn tell_threads(&self, event: Value) -> bool {
        self.clients.tell_apps(&HostEvent::Thread {
            event: event.to_string(),
        })
    }

    fn tell_ticket(&self, ticket: &Ticket) {
        if !ticket.is_hidden() {
            self.tell_threads(json!({ "type": "ticket", "ticket": ticket.told() }));
        }
        if let Some(asker) = &ticket.written_by.agent {
            self.tell_chat_agents(&asker.thread);
        }
        self.threads.changed.notify_waiters();
    }

    pub(crate) async fn handle_threads(self: &Arc<Self>, raw: &str) -> Result<Reply, HostError> {
        let ask: Ask =
            serde_json::from_str(raw).map_err(|error| HostError::Failed(error.to_string()))?;
        let answer = self.answer_threads(ask).await.map_err(HostError::Failed)?;
        Ok(Reply::Json(answer.to_string()))
    }

    async fn answer_threads(self: &Arc<Self>, ask: Ask) -> Result<Value, String> {
        let store = self.threads.store()?;
        let account = self.threads_account();
        // Every ticket named has to be this person's.
        let own = |id: &str| {
            store
                .get(id)?
                .filter(|ticket| ticket.account == account)
                .ok_or_else(|| "That message isn't on this computer anymore.".to_owned())
        };
        Ok(match ask {
            Ask::Submit(submit) => self.submit(*submit)?.told(),
            Ask::Open { thread } => {
                let mut open = store.open(&account, thread.as_deref())?;
                open.retain(|ticket| !ticket.is_hidden());
                // A plan can wait for its answer after the turn, and work can go on in the background.
                let worked_on: Vec<String> = lock(&self.threads.working).keys().cloned().collect();
                for id in worked_on {
                    if let Some(ticket) = store.get(&id)?.filter(|ticket| {
                        ticket.state.is_over()
                            && ticket.account == account
                            && thread
                                .as_ref()
                                .is_none_or(|thread| *thread == ticket.thread)
                            && self.threads.runner.is_kept(&ticket.session_key())
                    }) {
                        open.push(ticket);
                    }
                }
                json!({
                    "account": account,
                    "tickets": open.iter().map(Ticket::told).collect::<Vec<_>>(),
                    "unresponsive": *lock(&self.threads.unresponsive),
                })
            }
            Ask::Change {
                id,
                shown,
                text,
                request,
            } => {
                own(&id)?;
                let changed = store.change_waiting(&id, |ticket| {
                    ticket.work.shown = shown;
                    ticket.work.text = text;
                    if request.is_object() {
                        ticket.setup.request = request;
                    }
                })?;
                if let Some(ticket) = &changed {
                    self.tell_ticket(ticket);
                }
                json!(changed.is_some())
            }
            Ask::Remove { id } => {
                let ticket = own(&id)?;
                let gone = store.remove_waiting(&id)?;
                if gone {
                    lock(&self.threads.on_pages).remove(&id);
                    self.tell_threads(
                        json!({ "type": "removed", "ticket": id, "thread": ticket.thread }),
                    );
                    self.threads.poke();
                }
                json!(gone)
            }
            Ask::Order { thread, ids } => {
                store.order(&account, &thread, &ids)?;
                self.tell_queue(&thread);
                Value::Null
            }
            Ask::Hold { thread, held } => {
                store.hold(&account, &thread, if held { "paused" } else { "" })?;
                self.tell_queue(&thread);
                self.threads.poke();
                Value::Null
            }
            Ask::Stop { id, force } => {
                let ticket = own(&id)?;
                // The person's other messages wait until they go on. One they write from now on does that.
                if ticket.state != State::Waiting {
                    store.hold(&account, &ticket.thread, "paused")?;
                    self.tell_queue(&ticket.thread);
                }
                json!(self.stop_ticket(&ticket, force).await)
            }
            Ask::Steer {
                id,
                text,
                message,
                skills,
            } => {
                let taken = self
                    .threads
                    .runner
                    .steer(&own(&id)?, text, &message, skills)
                    .await;
                match taken {
                    Ok(taken) => json!(taken),
                    Err(runner::NotSent::Busy) => json!(false),
                    Err(runner::NotSent::Failed(why)) => return Err(why),
                }
            }
            Ask::Answer {
                id,
                request,
                answer,
            } => {
                let key = own(&id)?.session_key();
                self.threads
                    .runner
                    .answer(&key, &request, &answer, &account)
                    .await?;
                Value::Null
            }
            Ask::Verdict {
                id,
                number,
                verdict,
            } => {
                let key = own(&id)?.session_key();
                self.threads
                    .runner
                    .verdict(&key, number, &verdict.to_string());
                Value::Null
            }
            Ask::Call { id, call } => {
                let key = own(&id)?.session_key();
                self.threads.runner.call(&key, &call).await?
            }
            Ask::Settings {
                thread,
                run,
                request,
            } => {
                store.keep_settings(&account, &thread, &run, &request)?;
                Value::Null
            }
            Ask::Turn { id } => self.turn_now(&own(&id)?).await?,
            Ask::Agents { thread } => json!(self.chat_agents(thread.trim())),
            Ask::Rest { thread } => {
                self.threads
                    .runner
                    .close_idle(&account, thread.as_deref())
                    .await;
                Value::Null
            }
        })
    }

    fn submit(&self, asked: Submit) -> Result<Ticket, String> {
        let account = self.threads_account();
        if account.is_empty() || asked.account != account {
            return Err("Sign in to Misty on this computer first.".to_owned());
        }
        if !is_id(&asked.id) || !is_id(&asked.thread) || !is_id(&asked.engine) {
            return Err("This message has no proper name.".to_owned());
        }
        if asked.text.len() > LONGEST_TEXT {
            return Err("This message is too long.".to_owned());
        }
        let ticket = Ticket {
            id: asked.id,
            thread: asked.thread,
            engine: asked.engine,
            folder: asked.folder,
            held: if asked.held { "paused" } else { "" }.to_owned(),
            started_by: if asked.by_workflow {
                "workflow"
            } else {
                "person"
            }
            .to_owned(),
            parent: asked.run.parent_run_id.clone(),
            work: Work {
                shown: asked.shown,
                text: asked.text,
                attachments: asked.attachments,
                files: asked.files,
                ..Work::default()
            },
            setup: Setup {
                run: asked.run,
                request: asked.request,
                ..Setup::default()
            },
            ..self.empty_ticket()
        };
        // Writing in a thread that was stopped goes on with it: this message first, then the ones that waited.
        let store = self.threads.store()?;
        let open = store.open(&ticket.account, Some(&ticket.thread))?;
        let goes_on = !asked.held && open.iter().any(|other| other.held == "paused");
        // A worker can take the ticket as soon as it is saved.
        let id = ticket.id.clone();
        if asked.on_page.is_object() {
            lock(&self.threads.on_pages).insert(id.clone(), asked.on_page);
        }
        let added = self
            .add_ticket(ticket, &asked.needs, asked.in_front || goes_on)
            .inspect_err(|_| {
                lock(&self.threads.on_pages).remove(&id);
            })?;
        if goes_on {
            store.hold(&added.account, &added.thread, "")?;
            self.tell_queue(&added.thread);
        }
        Ok(added)
    }

    /// A ticket with nothing in it yet but who is signed in here and which computer this is.
    fn empty_ticket(&self) -> Ticket {
        let account = self.threads_account();
        Ticket {
            id: String::new(),
            thread: String::new(),
            engine: String::new(),
            folder: String::new(),
            state: State::Waiting,
            why: String::new(),
            held: String::new(),
            position: 0,
            written_by: WrittenBy {
                human: account.clone(),
                agent: None,
            },
            account,
            device: match self.own_device_id() {
                id if id.is_empty() => computer_name(),
                id => id,
            },
            started_by: String::new(),
            parent: String::new(),
            work: Work::default(),
            setup: Setup::default(),
            not_before: 0,
            created_at: now_ms(),
            started_at: None,
            ended_at: None,
        }
    }

    /// Saves a ticket in the queue. Everything else comes after that.
    fn add_ticket(
        &self,
        ticket: Ticket,
        needs: &[String],
        in_front: bool,
    ) -> Result<Ticket, String> {
        let (saved, is_new) = self.threads.store()?.add(&ticket, needs, in_front)?;
        if !is_new && (saved.account != ticket.account || saved.thread != ticket.thread) {
            return Err("This message was sent already, in another thread.".to_owned());
        }
        if is_new {
            self.tell_ticket(&saved);
            self.threads.poke();
        }
        Ok(saved)
    }

    /// The next ticket of a thread that goes on by itself, with the agent, folder, rights and settings it had last.
    fn next_in_thread(&self, thread: &str, text: &str) -> Result<Ticket, String> {
        let store = self.threads.store()?;
        let mut next = self.empty_ticket();
        let mut hops = 0;
        if let Some(last) = store.newest(&next.account, thread)? {
            hops = last.work.hops;
            next.engine = last.engine;
            next.folder = last.folder;
            next.setup = last.setup;
            next.setup.request = again(&next.setup.request, text);
            if let Some(from) = &mut next.setup.elsewhere {
                from.fresh = false;
            }
        } else {
            // Misty began this chat itself, and nothing was done in it yet.
            let known = self
                .wakes
                .load_chat_wake_context(thread)?
                .ok_or_else(|| "Nothing is known about this thread yet.".to_owned())?;
            next.engine = match known.engine.trim() {
                "" => "claude".to_owned(),
                engine => engine.to_owned(),
            };
            next.setup.run = AgentRun {
                mode: known.mode,
                folder: Some(PathBuf::from(&known.folder)),
                space_ids: known.space_ids,
                model: known.model,
                effort: known.effort,
                instructions: known.instructions,
                planning: known.planning,
                browser: known.browser,
                space_id: known.space_id,
                ..AgentRun::default()
            };
            next.folder = known.folder;
        }
        thread.clone_into(&mut next.thread);
        next.setup.run.title = String::new();
        next.work = Work {
            shown: text.to_owned(),
            text: text.to_owned(),
            by_itself: true,
            hops,
            ..Work::default()
        };
        Ok(next)
    }

    /// News for a thread that goes on by itself: an agent it started is done, something it waited for happened, or its
    /// goal isn't reached yet.
    pub(crate) fn add_wake_ticket(
        &self,
        id: &str,
        thread: &str,
        events: &[WakeEvent],
        text: &str,
        handed: Handed,
    ) -> Result<(), String> {
        let mut next = self.next_in_thread(thread, text)?;
        id.clone_into(&mut next.id);
        "wake".clone_into(&mut next.started_by);
        if let [only] = events {
            next.written_by.agent = tools::reporter(only);
            if next.written_by.agent.is_some() {
                "result".clone_into(&mut next.started_by);
            }
        }
        next.work.sources = handed.sources;
        next.work.continues = handed.continues_run_id;
        next.work.own_family = handed.own_family;
        self.add_ticket(next, &[], false).map(|_| ())
    }

    pub(super) fn tell_queue(&self, thread: &str) {
        // The queue of a shared workspace is on the server.
        if thread.starts_with(shared_workspaces::THREADS) {
            return;
        }
        let waiting = self
            .threads
            .store()
            .and_then(|store| store.open(&self.threads_account(), Some(thread)))
            .unwrap_or_default();
        self.tell_threads(json!({
            "type": "queue",
            "thread": thread,
            "tickets": waiting.iter().map(Ticket::told).collect::<Vec<_>>(),
        }));
    }

    /// A turn as it is right now, with what the app needs to answer for it.
    async fn turn_now(&self, ticket: &Ticket) -> Result<Value, String> {
        let asked = lock(&self.threads.working)
            .get(&ticket.id)
            .and_then(|worker| {
                let (answer, answered) = oneshot::channel();
                worker.send(Tell::Now(answer)).ok().map(|()| answered)
            });
        let now = match asked {
            Some(asked) => tokio::time::timeout(Duration::from_secs(5), asked)
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default(),
            None => TurnNow::default(),
        };
        Ok(json!({
            "ticket": ticket.told(),
            "said": now.said,
            "seq": now.seq,
            "request": ticket.setup.request,
        }))
    }

    /// Stops a ticket, wherever it is. The agents it started stop with it, when its run ends.
    async fn stop_ticket(self: &Arc<Self>, ticket: &Ticket, force: bool) -> bool {
        let Ok(store) = self.threads.store() else {
            return false;
        };
        let (id, key) = (ticket.id.clone(), ticket.session_key());
        // It may have been taken by a worker since it was read.
        let waited = store
            .change_waiting(&id, |ticket| "stopped".clone_into(&mut ticket.held))
            .ok()
            .flatten();
        if let Some(job) = waited.as_ref().and_then(|waited| waited.setup.job.clone()) {
            self.job_over(ticket.clone(), &job, JobEnd::stopped(), false)
                .await;
            self.threads.poke();
            return true;
        }
        if let Some(mut waited) = waited {
            let _ = store.set_state(&id, State::Stopped, "");
            waited.state = State::Stopped;
            waited.held.clear();
            self.tell_ticket(&waited);
            self.ticket_over(&waited, "").await;
            self.threads.poke();
            return true;
        }
        let state = store
            .get(&id)
            .ok()
            .flatten()
            .map_or(State::Unknown, |ticket| ticket.state);
        if matches!(state, State::Checking | State::Sending) {
            self.threads.stop_start(&id);
        }
        // A Bot's program does only its job, and ends with it.
        if ticket.setup.job.is_some() {
            return match state {
                State::Running => self.stop_session(&ticket.thread).await,
                state => matches!(state, State::Checking | State::Sending),
            };
        }
        // One program does all of a thread's turns, so this one is stopped only while it works on this ticket.
        if !self.threads.runner.works_on(&key, &id) {
            return matches!(state, State::Checking | State::Sending);
        }
        let outcome = self.threads.runner.stop(&key, ticket.owner(), force).await;
        if outcome == Some(StopOutcome::Unresponsive) && !force {
            self.offer_force_stop(ticket.clone());
        }
        true
    }

    /// Another device stops the agent of a session. As with Stop in the app, the person's other messages in its thread
    /// wait until they go on. Says which ticket is being stopped, if it is one.
    pub(crate) fn hold_for_stop(&self, session: &str) -> Option<Ticket> {
        let store = self.threads.store().ok()?;
        let account = self.threads_account();
        let ticket = store
            .open(&account, None)
            .ok()?
            .into_iter()
            .find(|ticket| ticket.state != State::Waiting && ticket.session_key() == session)?;
        // What else waits for a Bot goes on. Each of them is stopped by itself.
        if ticket.setup.job.is_some() {
            if matches!(ticket.state, State::Checking | State::Sending) {
                self.threads.stop_start(&ticket.id);
            }
            return None;
        }
        if let Err(why) = store.hold(&account, &ticket.thread, "paused") {
            tracing::warn!(%why, "the messages that wait couldn't be held");
        }
        self.tell_queue(&ticket.thread);
        if matches!(ticket.state, State::Checking | State::Sending) {
            self.threads.stop_start(&ticket.id);
        }
        Some(ticket)
    }

    /// Whether an agent of a thread has nothing to do, so a word for its turn would begin one outside the queue.
    pub(crate) fn is_between_tickets(&self, session: &str) -> bool {
        ticket::is_session_key(session) && !self.threads.runner.has_open_turn(session)
    }

    pub(crate) fn offer_force_stop(self: &Arc<Self>, ticket: Ticket) {
        if !lock(&self.threads.unresponsive).insert(ticket.id.clone()) {
            return;
        }
        self.tell_threads(json!({
            "type": "unresponsive", "ticket": ticket.id, "waiting": true,
        }));
        let this = self.clone();
        self.runtime.spawn(async move {
            tokio::time::sleep(FORCE_STOP_AFTER).await;
            if lock(&this.threads.unresponsive).remove(&ticket.id) {
                let key = ticket.session_key();
                if this.threads.runner.works_on(&key, &ticket.id) {
                    this.threads.runner.stop(&key, ticket.owner(), true).await;
                }
                this.tell_threads(json!({
                    "type": "unresponsive", "ticket": ticket.id, "waiting": false,
                }));
            }
        });
    }

    /// Stops the ticket of a run that was stopped somewhere else. False when the run has none.
    pub(crate) async fn stop_ticket_of_run(self: &Arc<Self>, run_id: &str) -> bool {
        let ticket = self
            .threads
            .store()
            .and_then(|store| store.get(run_id))
            .ok()
            .flatten();
        match ticket {
            Some(ticket) => {
                self.stop_ticket(&ticket, false).await;
                true
            }
            None => false,
        }
    }

    /// The agents a thread started that aren't done.
    pub(crate) fn chat_agents(&self, thread: &str) -> Vec<ChatAgent> {
        let mut agents: Vec<ChatAgent> = self
            .threads
            .store()
            .and_then(|store| store.asked_by(&self.threads_account(), thread))
            .unwrap_or_default()
            .into_iter()
            .filter(|ticket| !ticket.state.is_over())
            .map(|ticket| ChatAgent {
                state: match ticket.state {
                    State::Waiting => "queued",
                    State::NeedsYou => "waiting",
                    _ => "running",
                }
                .to_owned(),
                title: ticket.setup.run.title.clone(),
                id: ticket.id,
            })
            .collect();
        agents.sort_by(|a, b| a.id.cmp(&b.id));
        agents
    }

    /// Lets go of the run a ticket had asked for, when it didn't begin after all.
    fn give_back_run(&self, run_id: &str) {
        if let Some(run) = self.agent_runs.remove(run_id) {
            self.mcp_server.end_run(&run.mcp_token, run_id);
        }
    }
}
