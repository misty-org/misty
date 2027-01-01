//! Antigravity says little about its helpers and about commands in the background, but it writes down what they do.
//! While there is any of that, this looks into those files and tells what is new the way a message would.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use misty_core::clock::now_ms;
use serde_json::{json, Value};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use super::files::{plain_id, Home, Tail};
use super::story::{printed, time_of, Story};
use crate::engine::items::ItemStatus;
use crate::engine::providers::acp::dialect::text;
use crate::engine::providers::acp::{lock, run_effects, Shared};

/// What the dialect gets instead of a message when there is something for it here.
pub const DESK: &str = "misty/desk";

const LOOK_EVERY: Duration = Duration::from_secs(1);
const LOOK_SLOWLY: Duration = Duration::from_secs(3);
/// How long a helper that goes on may stay without any file of its own.
const TO_APPEAR: Duration = Duration::from_secs(20);
/// How long a helper must have said nothing after its last words to be done, when nobody says that it is.
const QUIET: Duration = Duration::from_secs(15);
const QUIET_WITH_HELPERS: Duration = Duration::from_secs(30 * 60);
/// How long a prompt may go without its answer after the model is done.
const UNANSWERED: Duration = Duration::from_secs(30);
/// A command is looked for only once it takes a while.
const TAKES_LONG: Duration = Duration::from_secs(3);
const MOST_CHILDREN: usize = 64;
const MOST_LOOKS: u32 = 5;
const SMALL: u64 = 16 * 1024;
const MEMBERS: u64 = 256 * 1024;
const MESSAGE: u64 = 1024 * 1024;
const FROM_END: u64 = 256 * 1024;

/// A helper that was asked for. Its row goes by `native`, and `call` is the call that started it, maybe with others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Worker {
    pub native: String,
    pub call: String,
    /// Its name in a swarm.
    pub name: Option<String>,
    pub role: String,
    pub prompt: String,
}

#[derive(Debug)]
pub enum Order {
    Launch(Vec<Worker>),
    /// The helper of this row works in this chat.
    Child {
        native: String,
        child: String,
    },
    /// Its call is over, and the helper goes on.
    Detached(String),
    Command {
        native: String,
        line: String,
    },
    /// This command went to the background as this task.
    Task {
        native: String,
        task: String,
    },
    /// A helper or a command is over.
    Over(String),
    /// The agent ended a reply, or did something else after one.
    Replied,
    Busy,
}

#[derive(Debug)]
pub enum News {
    Linked {
        child: String,
        native: String,
    },
    /// A step or words of a helper.
    Step {
        native: String,
        update: Value,
    },
    /// More about a command of the chat itself.
    Command(Value),
    Ended {
        native: String,
        status: ItemStatus,
        answer: Option<String>,
    },
    /// The model is done although its prompt has no answer, and the error it ended with.
    Idle(Option<String>),
    Model(String),
}

/// The dialect's end of it. Letting go of it ends the watching.
#[derive(Debug)]
pub struct Desk {
    pub root: String,
    orders: UnboundedSender<Order>,
    news: Arc<Mutex<Vec<News>>>,
}

impl Desk {
    pub fn order(&self, order: Order) {
        let _ = self.orders.send(order);
    }

    pub fn news(&self) -> Vec<News> {
        std::mem::take(&mut *lock(&self.news))
    }

    #[cfg(test)]
    pub fn on_its_own(root: &str) -> (Self, UnboundedReceiver<Order>, Arc<Mutex<Vec<News>>>) {
        let (orders, taken) = unbounded_channel();
        let news = Arc::new(Mutex::new(Vec::new()));
        let desk = Self {
            root: root.to_owned(),
            orders,
            news: Arc::clone(&news),
        };
        (desk, taken, news)
    }
}

static WAITING: Mutex<Vec<(u64, Desk)>> = Mutex::new(Vec::new());
static TICKETS: AtomicU64 = AtomicU64::new(1);

/// The desk with this number, once.
pub fn collect(ticket: u64) -> Option<Desk> {
    let mut waiting = lock(&WAITING);
    let at = waiting.iter().position(|(number, _)| *number == ticket)?;
    Some(waiting.remove(at).1)
}

fn tell(shared: &Arc<Shared>, params: &Value) {
    let effects = shared.state(|state| state.on_notification(DESK, params, now_ms()));
    run_effects(shared, effects);
}

/// Starts watching over a session that was just opened. It ends when the session does.
pub fn over(shared: &Arc<Shared>, home: Home, session: &str) {
    if !plain_id(session) {
        return;
    }
    let (orders, taken) = unbounded_channel();
    let news = Arc::new(Mutex::new(Vec::new()));
    let desk = Desk {
        root: session.to_owned(),
        orders,
        news: Arc::clone(&news),
    };
    let ticket = TICKETS.fetch_add(1, Ordering::Relaxed);
    lock(&WAITING).push((ticket, desk));
    tell(shared, &json!({ "ticket": ticket }));
    drop(collect(ticket));
    tokio::spawn(watch(
        Arc::downgrade(shared),
        Work::new(home, session),
        taken,
        news,
    ));
}

async fn watch(
    shared: Weak<Shared>,
    mut work: Work,
    mut orders: UnboundedReceiver<Order>,
    news: Arc<Mutex<Vec<News>>>,
) {
    loop {
        if work.rests() {
            match orders.recv().await {
                Some(order) => work.take(order),
                None => return,
            }
        } else if let Ok(order) = tokio::time::timeout(work.pace(), orders.recv()).await {
            match order {
                Some(order) => work.take(order),
                None => return,
            }
        }
        while let Ok(order) = orders.try_recv() {
            work.take(order);
        }
        if work.rests() {
            continue;
        }
        let Ok((back, told)) = tokio::task::spawn_blocking(move || {
            let told = work.look();
            (work, told)
        })
        .await
        else {
            return;
        };
        work = back;
        let Some(shared) = shared.upgrade() else {
            return;
        };
        let told = about_prompt(&shared, &mut work, told).await;
        if !told.is_empty() {
            lock(&news).extend(told);
            tell(&shared, &Value::Null);
        }
        let over =
            shared.state(|state| state.book.turn_open().is_none() && state.background() == 0);
        if over {
            work.forget();
        }
    }
}

/// Leaves out what no longer holds for the prompt that runs. A prompt that was let go of is also called off, so
/// Antigravity doesn't take the next message for a part of it.
async fn about_prompt(shared: &Arc<Shared>, work: &mut Work, told: Vec<News>) -> Vec<News> {
    let runs = lock(&shared.prompt).is_some();
    if work.stuck && !runs {
        let held =
            lock(&shared.held_prompt).is_some() && work.jobs.is_empty() && work.commands.is_empty();
        let free = shared.state(|state| state.book.turn_open().is_none());
        if held && free {
            let params = json!({ "sessionId": work.root });
            let _ = shared.notify("session/cancel", params).await;
        }
        work.stuck = false;
    }
    if !runs {
        work.replied = None;
    }
    let steered = lock(&shared.steer_prompt).is_some();
    let offered = lock(&shared.options).clone();
    told.into_iter()
        .filter(|news| match news {
            News::Idle(_) => {
                work.stuck |= runs && !steered;
                runs && !steered
            }
            News::Model(model) => offers(&offered, model),
            _ => true,
        })
        .collect()
}

/// Whether this is a model of the session's own list, so no inner name of Antigravity's is ever shown.
fn offers(options: &Value, model: &str) -> bool {
    options
        .as_array()
        .into_iter()
        .flatten()
        .filter(|option| option["id"] == "model" || option["category"] == "model")
        .flat_map(|option| option["options"].as_array().into_iter().flatten())
        .any(|choice| {
            choice["value"].as_str() == Some(model)
                || choice["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|nested| nested["value"].as_str() == Some(model))
        })
}

/// A helper as the files tell about it.
#[derive(Clone, Debug, Default)]
struct Launched {
    call: String,
    step: Option<i64>,
    role: String,
    prompt: String,
    at: Option<i64>,
}

#[derive(Debug)]
struct Job {
    worker: Worker,
    since: Instant,
    since_ms: i64,
    detached: Option<Instant>,
    child: Option<String>,
    tail: Tail,
    story: Story,
    inbox: Inbox,
    /// Tools it used, told a look later, so the ones Antigravity tells itself come first.
    later: Vec<Value>,
    quiet_since: Option<Instant>,
    was_member: bool,
    linked: bool,
    /// Its call said it is over. What is left is still told.
    over: bool,
}

#[derive(Debug)]
struct Command {
    native: String,
    line: String,
    since: Instant,
    since_ms: i64,
    task: Option<String>,
}

#[derive(Clone, Debug)]
struct Report {
    at: i64,
    text: String,
    /// Antigravity itself said that the helper is idle.
    idle: bool,
}

/// The messages a chat got.
#[derive(Debug, Default)]
struct Inbox {
    seen: HashSet<String>,
    /// The last message of each sender, or about each chat.
    from: HashMap<String, Report>,
    /// The last thing that gave it work, and the last time everything was stopped.
    asked: i64,
    stopped: i64,
}

fn inbox_of(session: &str) -> [&str; 4] {
    ["brain", session, ".system_generated", "messages"]
}

impl Inbox {
    fn look(&mut self, home: &Home, session: &str) {
        let folder = inbox_of(session);
        for name in home.names(&folder, ".json") {
            if name == "read.json" || self.seen.contains(&name) {
                continue;
            }
            let [brain, id, inner, messages] = folder;
            // One that is still being written is read the next time.
            let Some(message) = home.json(&[brain, id, inner, messages, &name], MESSAGE) else {
                continue;
            };
            self.seen.insert(name);
            self.take(&message);
        }
    }

    fn take(&mut self, message: &Value) {
        let at = time_of(&message["timestamp"]).unwrap_or(0);
        let sender = message["sender"].as_str().unwrap_or("");
        let content = message["content"].as_str().unwrap_or("").trim();
        let about = message["sourceMetadata"]["conversationId"].as_str();
        let system = sender == "system";
        if system && about.is_none() {
            let stopped = content.starts_with("[Notice]")
                && (content.contains("stopped due to server restart")
                    || content.contains("stopped due to user force cancellation"));
            if stopped {
                self.stopped = self.stopped.max(at);
            }
            return;
        }
        if !system {
            self.asked = self.asked.max(at);
        }
        let chat = if system { about.unwrap_or("") } else { sender };
        if self.from.get(chat).is_none_or(|known| known.at <= at) {
            let report = Report {
                at,
                text: content.to_owned(),
                idle: system && content.contains("has gone idle"),
            };
            self.from.insert(chat.to_owned(), report);
        }
    }
}

/// What is known of a member of a swarm.
#[derive(Clone, Debug)]
struct Member {
    child: String,
    stopped: bool,
    parked: bool,
}

/// Everything there is to look for now.
#[derive(Debug)]
struct Work {
    home: Home,
    root: String,
    jobs: Vec<Job>,
    commands: Vec<Command>,
    replied: Option<Instant>,
    /// The model of a reply that just ended wasn't looked up yet.
    ask_model: bool,
    model: Option<String>,
    /// A prompt was let go of without its answer.
    stuck: bool,
    tail: Tail,
    story: Story,
    inbox: Inbox,
    /// The helpers whose start was found, and how often the others were looked at.
    launched: HashMap<String, Launched>,
    looked: HashMap<String, u32>,
    /// The chats of helpers that are over, which no other helper gets.
    over: HashSet<String>,
}

impl Work {
    fn new(home: Home, root: &str) -> Self {
        Self {
            home,
            root: root.to_owned(),
            jobs: Vec::new(),
            commands: Vec::new(),
            replied: None,
            ask_model: false,
            model: None,
            stuck: false,
            tail: Tail::of(root, Some(FROM_END)),
            story: Story::of(root),
            inbox: Inbox::default(),
            launched: HashMap::new(),
            looked: HashMap::new(),
            over: HashSet::new(),
        }
    }

    fn rests(&self) -> bool {
        self.jobs.is_empty() && self.commands.is_empty() && self.replied.is_none() && !self.stuck
    }

    fn pace(&self) -> Duration {
        let moves = |job: &Job| {
            job.child.is_some() && job.quiet_since.is_none()
                || job.since.elapsed() < TO_APPEAR
                || job.detached.is_some_and(|at| at.elapsed() < TO_APPEAR)
        };
        let soon = self.stuck
            || self.jobs.iter().any(moves)
            || self
                .commands
                .iter()
                .any(|command| command.since.elapsed() < 10 * LOOK_SLOWLY);
        if soon {
            LOOK_EVERY
        } else {
            LOOK_SLOWLY
        }
    }

    fn forget(&mut self) {
        let children = self.jobs.drain(..).filter_map(|job| job.child);
        self.over.extend(children);
        self.commands.clear();
        self.replied = None;
        self.stuck = false;
    }

    fn job(&mut self, native: &str) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|job| job.worker.native == native)
    }

    fn take(&mut self, order: Order) {
        match order {
            Order::Launch(workers) => {
                for worker in workers {
                    if self.job(&worker.native).is_some() || self.jobs.len() >= MOST_CHILDREN {
                        continue;
                    }
                    self.jobs.push(Job {
                        worker,
                        since: Instant::now(),
                        since_ms: now_ms(),
                        detached: None,
                        child: None,
                        tail: Tail::of("", None),
                        story: Story::default(),
                        inbox: Inbox::default(),
                        later: Vec::new(),
                        quiet_since: None,
                        was_member: false,
                        linked: false,
                        over: false,
                    });
                }
            }
            Order::Child { native, child } => {
                if let Some(job) = self.job(&native).filter(|job| job.child.is_none()) {
                    job.link(&child);
                }
            }
            Order::Detached(native) => {
                if let Some(job) = self.job(&native) {
                    job.detached = Some(Instant::now());
                }
            }
            Order::Command { native, line } => self.commands.push(Command {
                native,
                line,
                since: Instant::now(),
                since_ms: now_ms(),
                task: None,
            }),
            Order::Task { native, task } => {
                let known = self
                    .commands
                    .iter_mut()
                    .find(|command| command.native == native);
                if let Some(command) = known {
                    command.task = Some(task);
                }
            }
            Order::Over(native) => {
                self.commands.retain(|command| command.native != native);
                if let Some(job) = self.job(&native) {
                    job.over = true;
                }
            }
            Order::Replied => {
                self.replied = Some(Instant::now());
                self.ask_model = true;
            }
            Order::Busy => self.replied = None,
        }
    }

    /// Reads what is new and says what came of it.
    fn look(&mut self) -> Vec<News> {
        let mut out = Vec::new();
        for step in self.tail.more(&self.home) {
            self.story.read(&step);
        }
        self.look_at_commands(&mut out);
        if !self.jobs.is_empty() {
            self.look_at_helpers(&mut out);
        }
        self.look_at_reply(&mut out);
        out
    }

    fn look_at_commands(&mut self, out: &mut Vec<News>) {
        let (root, tasks) = (&self.root, &self.story.tasks);
        for at in 0..self.commands.len() {
            let command = &self.commands[at];
            if command.task.is_some() || command.since.elapsed() < TAKES_LONG {
                continue;
            }
            let taken = |task: &String| {
                self.commands
                    .iter()
                    .any(|other| other.task.as_ref() == Some(task))
            };
            // The one it was started by, else the last new one with the same words.
            let task = tasks
                .iter()
                .filter(|(name, _)| !taken(name))
                .filter_map(|(name, task)| {
                    let same = command.native == format!("{root}:{}", task.step);
                    let new = task.at.is_some_and(|at| at + 5_000 >= command.since_ms);
                    let line = command.line.trim();
                    let alike = !line.is_empty()
                        && new
                        && task.command.as_deref().map(str::trim) == Some(line);
                    (same || alike).then_some((same, task.step, name.clone()))
                })
                .max();
            self.commands[at].task = task.map(|(_, _, name)| name);
        }
        self.commands.retain(|command| {
            let over = command
                .task
                .as_ref()
                .and_then(|task| tasks.get(task)?.over.as_ref());
            if let Some((status, words)) = over {
                let mut update = json!({
                    "sessionUpdate": "tool_call_update",
                    "toolCallId": command.native,
                    "status": status,
                });
                if !words.is_empty() {
                    update["rawOutput"] = printed(words);
                }
                out.push(News::Command(update));
            }
            over.is_none()
        });
    }

    fn look_at_reply(&mut self, out: &mut Vec<News>) {
        if self.replied.is_none() {
            return;
        }
        if let Some(model) = self.story.model.clone().filter(|_| self.ask_model) {
            self.ask_model = false;
            if self.model.as_ref() != Some(&model) {
                self.model = Some(model.clone());
                out.push(News::Model(model));
            }
        }
        let long = self.replied.is_some_and(|at| at.elapsed() >= UNANSWERED);
        let works = !self.commands.is_empty()
            || self.story.tasks_run()
            || self.jobs.iter().any(|job| !job.over);
        if long && self.story.quiet && !works {
            self.replied = None;
            out.push(News::Idle(self.story.error.clone()));
        }
    }

    fn look_at_helpers(&mut self, out: &mut Vec<News>) {
        self.inbox.look(&self.home, &self.root);
        let members = self.members();
        for job in &mut self.jobs {
            let named = job.worker.name.as_ref();
            let member = named
                .and_then(|name| members.get(name))
                .filter(|member| !self.over.contains(&member.child));
            if let (None, Some(member)) = (&job.child, member) {
                job.link(&member.child.clone());
            }
        }
        if self.jobs.iter().any(|job| job.child.is_none()) {
            self.find_children();
        }
        let mut left = Vec::new();
        for mut job in std::mem::take(&mut self.jobs) {
            let member = job
                .worker
                .name
                .as_ref()
                .and_then(|name| members.get(name))
                .filter(|member| job.child.as_ref() == Some(&member.child));
            let stopped = self.stopped_by_record(&job)
                || self.story.all_stopped.is_some_and(|at| at >= job.since_ms);
            if !job.look(&self.home, &self.inbox, member, stopped, out) {
                left.push(job);
            } else if let Some(child) = job.child {
                self.over.insert(child);
            }
        }
        self.jobs = left;
    }

    fn members(&self) -> HashMap<String, Member> {
        if self.jobs.iter().all(|job| job.worker.name.is_none()) {
            return HashMap::new();
        }
        let path = [
            "brain",
            self.root.as_str(),
            ".system_generated",
            "swarm",
            "members.json",
        ];
        let told = self.home.json(&path, MEMBERS).unwrap_or(Value::Null);
        let members = told["members"].as_object().into_iter().flatten();
        members
            .filter(|(_, about)| about["role"] != "coordinator")
            .filter_map(|(name, about)| {
                let child = text(about, "conversation_id").filter(|child| plain_id(child))?;
                let is = |key: &str, wanted: &[&str]| {
                    about[key].as_str().is_some_and(|value| {
                        wanted.iter().any(|one| value.eq_ignore_ascii_case(one))
                    })
                };
                let member = Member {
                    child: child.to_owned(),
                    stopped: about["killed"] == true
                        || is("desired_state", &["KILLED", "STOPPED"])
                        || is("phase", &["KILLED", "STOPPED"]),
                    parked: is("wake_mode", &["mentions", "anything", "all", "any"]),
                };
                Some((name.trim_start_matches('@').to_owned(), member))
            })
            .collect()
    }

    fn record(&self, child: &str) -> Option<Value> {
        let file = format!("{child}.json");
        let path = [
            "brain",
            self.root.as_str(),
            ".system_generated",
            "subagents",
            file.as_str(),
        ];
        self.home.json(&path, SMALL)
    }

    fn stopped_by_record(&self, job: &Job) -> bool {
        job.child
            .as_deref()
            .and_then(|child| self.record(child))
            .is_some_and(|record| record["state"] == "SUBAGENT_STATE_KILLED")
    }

    /// Finds the chats of the helpers that have none yet.
    fn find_children(&mut self) {
        let folder = [
            "brain",
            self.root.as_str(),
            ".system_generated",
            "subagents",
        ];
        let mut looks = 0;
        for name in self.home.names(&folder, ".json") {
            let child = name.trim_end_matches(".json").to_owned();
            let tries = self.looked.get(&child).copied().unwrap_or(0);
            if self.launched.contains_key(&child)
                || tries >= MOST_LOOKS
                || looks >= MOST_CHILDREN
                || !plain_id(&child)
            {
                continue;
            }
            looks += 1;
            match self.launch_of(&child) {
                Some(launched) => {
                    self.launched.insert(child, launched);
                }
                None => {
                    self.looked.insert(child, tries + 1);
                }
            }
        }
        while let Some((at, child)) = self.next_link() {
            self.jobs[at].link(&child);
        }
    }

    /// The surest pair of a helper without a chat and a chat without a helper.
    fn next_link(&self) -> Option<(usize, String)> {
        let linked: HashSet<&str> = self
            .jobs
            .iter()
            .filter_map(|job| job.child.as_deref())
            .collect();
        let mut best = None;
        for (child, launched) in &self.launched {
            if linked.contains(child.as_str()) || self.over.contains(child) {
                continue;
            }
            for (at, job) in self.jobs.iter().enumerate() {
                if job.child.is_some() {
                    continue;
                }
                if let Some(fit) = self.fits(job, launched) {
                    // Of helpers that look the same, the first gets the oldest chat.
                    best = best.max(Some((fit, Reverse((at, launched.at, child)))));
                }
            }
        }
        let (_, Reverse((at, _, child))) = best?;
        Some((at, child.clone()))
    }

    /// How the message that started a helper names the call it came from.
    fn launch_of(&self, child: &str) -> Option<Launched> {
        let role = self
            .record(child)
            .and_then(|record| text(&record["subagentDescriptor"], "role").map(str::to_owned));
        let [brain, id, inner, messages] = inbox_of(child);
        for name in self.home.names(&[brain, id, inner, messages], ".json") {
            let Some(message) = self
                .home
                .json(&[brain, id, inner, messages, &name], MESSAGE)
                .filter(|message| message["sender"] == self.root.as_str())
            else {
                continue;
            };
            let from = &message["sourceMetadata"]["tool"];
            let call = &from["toolCall"];
            if !matches!(
                call["name"].as_str(),
                Some("invoke_subagent" | "start_subagent" | "swarm")
            ) {
                continue;
            }
            let args: Value = call["argumentsJson"]
                .as_str()
                .and_then(|args| serde_json::from_str(args).ok())
                .unwrap_or(Value::Null);
            return Some(Launched {
                call: call["id"].as_str().unwrap_or("").to_owned(),
                step: from["stepIndex"].as_i64(),
                role: text(&args, "Role")
                    .map(str::to_owned)
                    .or(role)
                    .unwrap_or_default(),
                prompt: text(&args, "Prompt")
                    .or_else(|| text(&message, "content"))
                    .unwrap_or("")
                    .to_owned(),
                at: time_of(&message["timestamp"]),
            });
        }
        None
    }

    /// How sure it is that this helper is the one that was asked for there.
    fn fits(&self, job: &Job, launched: &Launched) -> Option<u8> {
        let step = |call: &str| {
            call.strip_prefix(self.root.as_str())?
                .strip_prefix(':')?
                .parse::<i64>()
                .ok()
        };
        let own = step(&job.worker.call);
        let by_step = own.zip(launched.step).is_some_and(|(own, at)| {
            // The answers of a step's calls come right after it, before the next step.
            let next = self
                .jobs
                .iter()
                .filter_map(|other| step(&other.worker.call))
                .filter(|other| *other > own)
                .min();
            at > own && next.is_none_or(|next| at <= next)
        });
        let by_call = !launched.call.is_empty() && launched.call == job.worker.call;
        let same = |one: &str, other: &str| !one.is_empty() && one.trim() == other.trim();
        let alike = u8::from(same(&job.worker.prompt, &launched.prompt)) * 2
            + u8::from(same(&job.worker.role, &launched.role));
        if by_call || by_step {
            return Some(4 + alike);
        }
        let named_otherwise = self
            .jobs
            .iter()
            .any(|other| other.worker.call == launched.call);
        let new = launched.at.is_some_and(|at| at + 5_000 >= job.since_ms);
        (!named_otherwise && new && alike >= 2).then_some(alike)
    }
}

impl Job {
    fn link(&mut self, child: &str) {
        if !plain_id(child) {
            return;
        }
        self.child = Some(child.to_owned());
        self.tail = Tail::of(child, None);
        self.story = Story::of(child);
    }

    fn step(&self, update: Value) -> News {
        News::Step {
            native: self.worker.native.clone(),
            update,
        }
    }

    /// Tells what is new of it. Returns whether it is over.
    fn look(
        &mut self,
        home: &Home,
        root: &Inbox,
        member: Option<&Member>,
        stopped: bool,
        out: &mut Vec<News>,
    ) -> bool {
        let Some(child) = self.child.clone() else {
            let lost = self.detached.is_some_and(|at| at.elapsed() >= TO_APPEAR);
            if lost && !self.over {
                out.push(self.ended(ItemStatus::Completed, None));
            }
            return lost || self.over;
        };
        if !std::mem::replace(&mut self.linked, true) {
            out.push(News::Linked {
                child: child.clone(),
                native: self.worker.native.clone(),
            });
        }
        let before: Vec<Value> = std::mem::take(&mut self.later);
        out.extend(before.into_iter().map(|update| self.step(update)));
        self.inbox.look(home, &child);
        let mut fresh = Vec::new();
        for line in self.tail.more(home) {
            fresh.extend(self.story.read(&line));
        }
        if !fresh.is_empty() || !self.story.quiet {
            self.quiet_since = None;
        }
        self.later = fresh;
        if self.story.quiet && self.later.is_empty() && self.quiet_since.is_none() {
            self.quiet_since = Some(Instant::now());
        }
        self.was_member |= member.is_some();
        let end = self.end(home, &child, root, member, stopped);
        let Some((status, answer)) = end.filter(|_| self.later.is_empty()) else {
            return false;
        };
        let rest = self.story.close();
        out.extend(rest.into_iter().map(|update| self.step(update)));
        if self.detached.is_some() && !self.over {
            out.push(self.ended(status, answer));
            return true;
        }
        // Its call still says how it ended.
        self.over
    }

    fn ended(&self, status: ItemStatus, answer: Option<String>) -> News {
        News::Ended {
            native: self.worker.native.clone(),
            status,
            answer,
        }
    }

    /// How it ended, if the files say that it did.
    fn end(
        &self,
        home: &Home,
        child: &str,
        root: &Inbox,
        member: Option<&Member>,
        stopped: bool,
    ) -> Option<(ItemStatus, Option<String>)> {
        if self.over {
            return Some((ItemStatus::Completed, None));
        }
        let gone = self.was_member && member.is_none();
        let halted = root.stopped > self.since_ms && root.stopped >= self.inbox.asked;
        if stopped || gone || halted || member.is_some_and(|member| member.stopped) {
            return Some((ItemStatus::Interrupted, None));
        }
        if self.story.tasks_run() {
            return None;
        }
        let report = root.from.get(child);
        let current = report.is_some_and(|report| report.at >= self.inbox.asked);
        let idle = current && report.is_some_and(|report| report.idle);
        let quiet = |time: Duration| self.quiet_since.is_some_and(|at| at.elapsed() >= time);
        let done = if idle {
            self.story.quiet || !self.story.started()
        } else if let Some(member) = member {
            (member.parked && self.story.started()) || quiet(QUIET_WITH_HELPERS)
        } else if self.quiet_since.is_some() && self.helpers_work(home, child) {
            quiet(QUIET_WITH_HELPERS)
        } else {
            (current && self.story.quiet) || quiet(QUIET)
        };
        if !done {
            return None;
        }
        if let Some(error) = self.story.error.as_deref() {
            let said = super::notices::explain(error)
                .map(|failure| failure.message)
                .or_else(|| Some(error.to_owned()).filter(|error| !error.is_empty()));
            return Some((ItemStatus::Failed, said));
        }
        // What it reported can say more than its last words.
        let said = report
            .filter(|report| !report.idle && report.text.len() > self.story.words.len())
            .map(|report| report.text.clone());
        Some((ItemStatus::Completed, said))
    }

    /// Whether helpers of its own have not reported to it yet.
    fn helpers_work(&self, home: &Home, child: &str) -> bool {
        let folder = ["brain", child, ".system_generated", "subagents"];
        home.names(&folder, ".json")
            .iter()
            .take(MOST_CHILDREN)
            .any(|name| {
                let [brain, id, inner, records] = folder;
                let own = name.trim_end_matches(".json");
                !self.inbox.from.contains_key(own)
                    && home
                        .json(&[brain, id, inner, records, name], SMALL)
                        .is_some_and(|record| record["state"] != "SUBAGENT_STATE_KILLED")
            })
    }
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
