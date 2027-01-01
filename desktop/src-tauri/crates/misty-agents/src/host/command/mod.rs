//! What `misty` does for an agent in its chat: one short command for everything Misty can do. The command itself is in the
//! misty-cli crate and passes on what was typed. Nothing is decided here either.
//! Every command becomes a call to one of Misty's tools, so permits, the owner's answers and Stop hold as for any other.
//! When the person has to answer or sign in, the command waits for them and goes on.

mod help;
pub(crate) mod outside;
pub(crate) mod person;
mod show;
pub(crate) mod terminal;
mod words;

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use misty_core::protocol::agent_runs::TAKEN_OVER;
use serde_json::{json, Map, Value};
use tokio::sync::watch;

use crate::host::mcp::mcp_server::{
    cache::FRESH,
    offered,
    person::{CONFIRM, SAID_YES},
    split_tool_name, HostMcpServer, CALLER_GONE, PROGRESS_REPORTER,
};
use crate::tools::{catalog, ActionSpec};

pub(crate) const GUIDE: &str = include_str!("guide.md");

/// Agent programs give up on a shell command after two minutes, so a longer wait is handed back before that.
const HAND_BACK: Duration = Duration::from_secs(90);
/// How often a waiting command looks whether its agent still listens.
const LOOK: Duration = Duration::from_secs(1);
const SIGN_IN_LOOK: Duration = Duration::from_secs(3);
const SIGN_IN_WAIT: Duration = Duration::from_secs(30 * 60);
/// Agents give up on a tool sooner than on a shell command that says it is waiting.
const SIGN_IN_WAIT_OF_A_TOOL: Duration = Duration::from_secs(4 * 60);
/// How long an answer nobody fetched is kept.
const KEEP_WAITING: Duration = Duration::from_secs(40 * 60);

/// What the command ends with. 0 is done.
const FAILED: i32 = 1;
const MISTAKE: i32 = 2;
const WAITS: i32 = 3;
const REFUSED: i32 = 4;

const CHAT_OVER: &str = "Misty's commands work only while this chat is answering.";

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the command prints.
#[derive(Debug, Default)]
pub(crate) struct Said {
    text: String,
    code: i32,
    /// Why it failed, in one word for programs.
    why: &'static str,
    /// The same as `text`, for who asked with `--json`.
    data: Value,
    is_json: bool,
    /// What the person has to say yes to in their terminal before it is done.
    ask: Option<String>,
    /// Base64 and type of each picture. The command saves them where its agent can open them.
    pictures: Vec<(String, String)>,
}

impl Said {
    fn ok(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    fn no(code: i32, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            code,
            why: match code {
                MISTAKE => "usage",
                WAITS => "waiting",
                REFUSED => "refused",
                _ => "failed",
            },
            ..Self::default()
        }
    }

    /// What it gave, for programs. Every command has this shape: `{ok, result}` or `{ok, error: {code, message}}`.
    fn result(&self) -> Value {
        if self.code == 0 {
            let result = if self.data.is_null() {
                json!({ "text": self.text })
            } else {
                self.data.clone()
            };
            return json!({ "ok": true, "result": result });
        }
        let mut error = json!({ "code": self.why, "message": self.text });
        if !self.data.is_null() {
            error["details"] = self.data.clone();
        }
        json!({ "ok": false, "error": error })
    }

    fn for_programs(mut self) -> Self {
        self.text = self.result().to_string();
        self.is_json = true;
        self
    }

    pub(crate) fn wire(&self) -> Value {
        json!({
            "text": self.text,
            "code": self.code,
            "json": self.is_json,
            "ask": self.ask,
            "pictures": self.pictures.iter()
                .map(|(data, kind)| json!({ "data": data, "type": kind }))
                .collect::<Vec<_>>(),
        })
    }
}

/// What an agent typed, or the person in a terminal of their own.
pub(crate) struct Typed {
    pub words: Vec<String>,
    pub input: Option<String>,
    pub folder: String,
    /// It came through the tool `misty`, and not from a shell.
    pub as_tool: bool,
    /// The question the person said yes to.
    pub yes: Option<String>,
}

fn wants_json(words: &[String]) -> bool {
    let flags = words.iter().take_while(|word| *word != "--");
    flags.into_iter().any(|word| word == "--json")
}

/// A command that still runs.
struct Work {
    token: String,
    run: String,
    said: Mutex<Receiver<Said>>,
    gone: watch::Sender<bool>,
}

pub(crate) struct Commands {
    server: Weak<HostMcpServer>,
    runtime: tokio::runtime::Handle,
    /// The page each chat used last.
    tabs: Mutex<HashMap<String, String>>,
    waiting: Mutex<HashMap<String, Arc<Work>>>,
    /// Agents the person started in other programs.
    outside: outside::Outside,
}

/// One command and the chat it is for.
struct Call<'a> {
    server: &'a HostMcpServer,
    token: &'a str,
}

struct Answer {
    data: Value,
    text: String,
    failed: bool,
    pictures: Vec<(String, String)>,
}

impl Call<'_> {
    async fn tool(&self, name: &str, input: &Value) -> Answer {
        let window_open = self
            .server
            .control_opt()
            .is_some_and(|control| control.clients.apps() > 0);
        let result = self
            .server
            .call_tool_detailed(self.token, name, input, window_open)
            .await
            .result;
        let parts = result["content"].as_array().cloned().unwrap_or_default();
        let text = |part: &Value| part["text"].as_str().map(str::to_owned);
        Answer {
            text: parts.iter().filter_map(text).collect::<Vec<_>>().join("\n"),
            failed: result["isError"] == true,
            pictures: parts
                .iter()
                .filter(|part| part["type"] == "image")
                .filter_map(|part| {
                    let kind = part["mimeType"].as_str().unwrap_or("image/png");
                    Some((part["data"].as_str()?.to_owned(), kind.to_owned()))
                })
                .collect(),
            data: result["structuredContent"].clone(),
        }
    }

    /// The rows of a list, whatever the list is called.
    async fn rows(&self, list: &str, input: Value) -> Option<Vec<Value>> {
        let answer = self.tool(list, &input).await;
        if answer.failed {
            return None;
        }
        Some(
            answer
                .data
                .as_object()?
                .values()
                .filter_map(Value::as_array)
                .flatten()
                .filter(|row| row.is_object())
                .cloned()
                .collect(),
        )
    }

    /// The ID behind a name. What was kept may be from before it was made, so a name it doesn't have is looked up again.
    async fn named(
        &self,
        list: &str,
        given: Value,
        field: &str,
        what: &str,
        name: &str,
    ) -> Result<Option<String>, String> {
        let Some(rows) = self.rows(list, given.clone()).await else {
            return Ok(None);
        };
        if let Ok(id) = pick(&rows, field, what, name) {
            return Ok(Some(id));
        }
        let Some(rows) = FRESH.scope(true, self.rows(list, given)).await else {
            return Ok(None);
        };
        pick(&rows, field, what, name).map(Some)
    }
}

const NAMES: [&str; 6] = ["name", "title", "displayName", "username", "key", "label"];

fn names_of(row: &Value) -> impl Iterator<Item = &str> {
    NAMES
        .iter()
        .filter_map(|name| row[*name].as_str())
        .filter(|name| !name.trim().is_empty())
}

fn id_of<'a>(row: &'a Value, field: &str) -> Option<&'a str> {
    let person = field.ends_with("UserId");
    [if person { "userId" } else { "id" }, field, "id"]
        .iter()
        .find_map(|name| row[*name].as_str())
}

fn looks_like_an_id(text: &str) -> bool {
    let solid = |text: &str| {
        text.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    let digits = text.chars().filter(char::is_ascii_digit).count();
    solid(text) && text.len() >= 16 && digits >= 3
}

/// What a field names, and the list its names are in.
fn list_of(spec: &ActionSpec, field: &str) -> Option<(&'static str, &'static str)> {
    Some(match field {
        "teamId" => ("team", "teams.list"),
        "channelId" => ("channel", "spaces.channels_list"),
        "assigneeUserId" | "leadUserId" => ("person", "spaces.members_list"),
        "projectId" if spec.domain == "teams" => ("project", "teams.project_list"),
        "projectId" => ("project", "projects.list"),
        "folderId" => ("folder", "build.list_folders"),
        "botId" | "toBotId" => ("Bot", "bots.list"),
        _ => return None,
    })
}

fn pick(rows: &[Value], field: &str, what: &str, said: &str) -> Result<String, String> {
    let wanted = said.trim().trim_start_matches(['#', '@']).to_lowercase();
    if let Some(id) = rows
        .iter()
        .filter_map(|row| id_of(row, field))
        .find(|id| *id == said)
    {
        return Ok(id.to_owned());
    }
    let mut ids: Vec<&str> = rows
        .iter()
        .filter(|row| names_of(row).any(|name| name.to_lowercase() == wanted))
        .filter_map(|row| id_of(row, field))
        .collect();
    ids.dedup();
    match ids.as_slice() {
        [id] => Ok((*id).to_owned()),
        [] => Err(format!(
            "There is no {what} called \"{said}\". There is: {}.",
            listed(rows, field, false)
        )),
        _ => Err(format!(
            "More than one {what} is called \"{said}\". Use its ID: {}.",
            listed(rows, field, true)
        )),
    }
}

fn listed(rows: &[Value], field: &str, with_ids: bool) -> String {
    let all: Vec<String> = rows
        .iter()
        .take(30)
        .filter_map(|row| {
            let name = names_of(row).next()?;
            Some(match id_of(row, field) {
                Some(id) if with_ids => format!("{name} ({id})"),
                _ => name.to_owned(),
            })
        })
        .collect();
    if all.is_empty() {
        "nothing yet".to_owned()
    } else {
        all.join(", ")
    }
}

/// Writes the names of Misty's tools in a message the way the command takes them.
pub(crate) fn in_our_words(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.';
    while let Some(start) = rest.find(|c: char| c.is_ascii_lowercase()) {
        let (before, from) = rest.split_at(start);
        let inside = before.chars().next_back().is_some_and(part)
            || (before.is_empty() && out.chars().next_back().is_some_and(part));
        let end = from.find(|c: char| !part(c)).unwrap_or(from.len());
        let (word, after) = from.split_at(end);
        let bare = word.trim_end_matches('.');
        out.push_str(before);
        let tool = (!inside && bare.contains(['_', '.']))
            .then(|| split_tool_name(bare))
            .flatten()
            .and_then(|(domain, action)| crate::tools::lookup(&domain, &action));
        match tool {
            Some(spec) => {
                out.push_str(&format!("`{}`", words::name_of(spec)));
                out.push_str(&word[bare.len()..]);
            }
            None => out.push_str(word),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

impl Commands {
    pub(crate) fn new(server: &Arc<HostMcpServer>, runtime: tokio::runtime::Handle) -> Arc<Self> {
        Arc::new(Self {
            server: Arc::downgrade(server),
            runtime,
            tabs: Mutex::default(),
            waiting: Mutex::default(),
            outside: outside::Outside::default(),
        })
    }

    /// Runs a command for the chat this token belongs to. `listens` says whether the agent still waits for it. Blocks.
    pub(crate) fn run(
        self: &Arc<Self>,
        token: &str,
        typed: Typed,
        listens: impl FnMut() -> bool,
    ) -> Said {
        let run = self
            .server
            .upgrade()
            .and_then(|server| server.run_config(token))
            .map(|run| run.job_id);
        let Some(run) = run.filter(|_| !token.is_empty()) else {
            return Said::no(FAILED, CHAT_OVER);
        };
        self.run_as(token, run, typed, None, listens)
    }

    fn run_as(
        self: &Arc<Self>,
        token: &str,
        run: String,
        typed: Typed,
        from: Option<outside::Agent>,
        listens: impl FnMut() -> bool,
    ) -> Said {
        if typed.words.first().is_some_and(|word| word == "wait") {
            let id = typed.words.get(1).map(String::as_str);
            return match self.take_waiting(token, id) {
                Some((id, work)) => self.follow(work, Some(id), true, listens),
                None => Said::ok("Nothing is waiting."),
            };
        }
        let work = self.start(token, run, typed, from);
        self.follow(work, None, true, listens)
    }

    /// Runs a command the person typed in a terminal of their own, with their rights. `person` has made sure it is them.
    pub(super) fn run_for_person(
        self: &Arc<Self>,
        _it_is_them: person::Person,
        typed: Typed,
        listens: impl FnMut() -> bool,
    ) -> Said {
        let Some(server) = self.server.upgrade() else {
            return Said::no(FAILED, "Misty is closing.");
        };
        let _runtime = self.runtime.enter();
        let token = match server.begin_for_person() {
            Ok(token) => token,
            Err(why) => return Said::no(FAILED, why),
        };
        let work = self.start(&token, token.clone(), typed, None);
        let said = self.follow(work, None, false, listens);
        server.unregister_run(&token);
        said
    }

    fn start(
        self: &Arc<Self>,
        token: &str,
        run: String,
        typed: Typed,
        from: Option<outside::Agent>,
    ) -> Arc<Work> {
        let (tell, said) = std::sync::mpsc::channel();
        let (gone, is_gone) = watch::channel(false);
        let (me, for_token) = (Arc::clone(self), token.to_owned());
        self.runtime.spawn(async move {
            let _busy = from.as_ref().and_then(|agent| me.busy_outside(agent));
            let work = async {
                if let Some(agent) = &from {
                    if let Err(said) = me.let_in(&for_token, agent).await {
                        return said;
                    }
                }
                me.answer(&for_token, &typed).await
            };
            let answer = CALLER_GONE
                .scope(is_gone, PROGRESS_REPORTER.scope(None, work))
                .await;
            let _ = tell.send(answer);
        });
        Arc::new(Work {
            token: token.to_owned(),
            run,
            said: Mutex::new(said),
            gone,
        })
    }

    /// Runs what an agent gave the tool `misty`, one command after the other until one fails. The call itself waits for
    /// the person, so there is nothing to come back for.
    pub(crate) async fn as_tool(&self, token: &str, arguments: &Value) -> Value {
        let line = arguments["run"].as_str().unwrap_or_default();
        let mut shown = Said::default();
        match crate::tools::command_line::split(line) {
            Err(why) => shown = Said::no(MISTAKE, why),
            Ok(commands) => {
                for words in commands {
                    let said = if words.first().is_some_and(|word| word == "wait") {
                        Said::ok("Nothing is waiting.")
                    } else {
                        let typed = Typed {
                            words,
                            input: arguments["input"].as_str().map(str::to_owned),
                            folder: String::new(),
                            as_tool: true,
                            yes: None,
                        };
                        self.answer(token, &typed).await
                    };
                    if !shown.text.is_empty() {
                        shown.text.push('\n');
                    }
                    shown.text.push_str(said.text.trim_end());
                    shown.pictures.extend(said.pictures);
                    shown.code = said.code;
                    if said.code != 0 {
                        break;
                    }
                }
            }
        }
        let mut content = vec![json!({ "type": "text", "text": shown.text })];
        content.extend(
            shown
                .pictures
                .iter()
                .map(|(data, kind)| json!({ "type": "image", "data": data, "mimeType": kind })),
        );
        json!({ "content": content, "isError": matches!(shown.code, FAILED | MISTAKE | REFUSED) })
    }

    fn take_waiting(&self, token: &str, id: Option<&str>) -> Option<(String, Arc<Work>)> {
        let mut waiting = lock(&self.waiting);
        let id = waiting
            .iter()
            .find(|(known, work)| work.token == token && id.is_none_or(|id| id == known.as_str()))
            .map(|(known, _)| known.clone())?;
        let work = waiting.remove(&id)?;
        Some((id, work))
    }

    fn is_over(&self, work: &Work) -> bool {
        self.server
            .upgrade()
            .and_then(|server| server.run_config(&work.token))
            .is_none_or(|run| run.job_id != work.run)
    }

    fn follow(
        self: &Arc<Self>,
        work: Arc<Work>,
        id: Option<String>,
        hands_back: bool,
        mut listens: impl FnMut() -> bool,
    ) -> Said {
        let began = Instant::now();
        loop {
            let heard = lock(&work.said).recv_timeout(LOOK);
            match heard {
                Ok(said) => return said,
                Err(RecvTimeoutError::Disconnected) => {
                    return Said::no(FAILED, "The result is unknown. Check before repeating it.");
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            if self.is_over(&work) || !listens() {
                let _ = work.gone.send(true);
                return Said::no(FAILED, CHAT_OVER);
            }
            if hands_back && began.elapsed() >= HAND_BACK {
                return self.hand_back(work, id);
            }
        }
    }

    /// Lets the agent's shell have its turn back while the command goes on.
    fn hand_back(self: &Arc<Self>, work: Arc<Work>, id: Option<String>) -> Said {
        let is_new = id.is_none();
        let id = id.unwrap_or_else(|| crate::host::remote::remote_control::random_id("w_"));
        lock(&self.waiting).insert(id.clone(), Arc::clone(&work));
        if is_new {
            let (me, id) = (Arc::downgrade(self), id.clone());
            self.runtime.spawn(async move {
                let began = Instant::now();
                loop {
                    tokio::time::sleep(LOOK).await;
                    let Some(me) = me.upgrade() else { return };
                    if me.is_over(&work) || began.elapsed() > KEEP_WAITING {
                        let _ = work.gone.send(true);
                        lock(&me.waiting).remove(&id);
                        return;
                    }
                }
            });
        }
        Said::no(
            WAITS,
            format!(
                "Still waiting, most likely for the person. To go on waiting, run: misty wait {id}"
            ),
        )
    }

    async fn answer(&self, token: &str, typed: &Typed) -> Said {
        let said = if typed.words.first().is_some_and(|word| word == "batch") {
            self.batch(token, typed).await
        } else {
            self.one(token, typed).await
        };
        if wants_json(&typed.words) {
            said.for_programs()
        } else {
            said
        }
    }

    /// Runs the commands it is given on standard input, one on each line, until one fails.
    async fn batch(&self, token: &str, typed: &Typed) -> Said {
        let lines = typed.input.as_deref().unwrap_or_default();
        let commands = match crate::tools::command_line::split(lines) {
            Ok(commands) => commands,
            Err(why) => return Said::no(MISTAKE, why),
        };
        if commands.iter().all(Vec::is_empty) {
            return Said::no(
                MISTAKE,
                "Give the commands on standard input, one on each line.",
            );
        }
        let (mut shown, mut done) = (Said::default(), Vec::new());
        let all = commands.len();
        for words in commands {
            let name = format!(
                "misty {}",
                words.iter().take(2).cloned().collect::<Vec<_>>().join(" ")
            );
            let first = words.first().map(String::as_str);
            let said = if matches!(first, Some("batch" | "wait")) {
                Said::no(MISTAKE, "This can't be one of several commands.")
            } else {
                let typed = Typed {
                    words,
                    input: None,
                    folder: typed.folder.clone(),
                    as_tool: typed.as_tool,
                    yes: None,
                };
                self.one(token, &typed).await
            };
            if !shown.text.is_empty() {
                shown.text.push('\n');
            }
            shown.pictures.extend(said.pictures);
            if said.code != 0 {
                shown.code = said.code;
                shown.why = said.why;
                let left = all - done.len() - 1;
                shown.text.push_str(&format!(
                    "`{name}`: {}\n{} done before it, {left} after it not run.",
                    said.text.trim_end(),
                    done.len()
                ));
                break;
            }
            shown.text.push_str(said.text.trim_end());
            done.push(if said.data.is_null() {
                json!({ "text": said.text })
            } else {
                said.data
            });
        }
        shown.data = Value::Array(done);
        shown
    }

    async fn one(&self, token: &str, typed: &Typed) -> Said {
        let Some(server) = self.server.upgrade() else {
            return Said::no(FAILED, CHAT_OVER);
        };
        let call = Call {
            server: &server,
            token,
        };
        let asks_help = |word: &String| matches!(word.as_str(), "--help" | "-h");
        let first = typed.words.first().map(String::as_str);
        let for_help = matches!(first, None | Some("help" | "guide"));
        let asked_for_help = for_help || typed.words.iter().any(asks_help);
        if asked_for_help || matches!(first, Some("commands" | "completion")) {
            let Some(view) = server.view_of(token) else {
                return Said::no(FAILED, CHAT_OVER);
            };
            let all: Vec<&ActionSpec> = catalog()
                .iter()
                .filter(|spec| offered(spec, &view))
                .collect();
            let reader = if typed.as_tool {
                help::For::AgentWithTheTool
            } else {
                help::For::AgentInAShell
            };
            return help::about(&typed.words, &all, reader);
        }
        if first == Some("sign-in") {
            return self.sign_in(&call, &typed.words[1..], typed.as_tool).await;
        }
        let mut asked = match words::read(&typed.words, typed.input.as_deref(), &typed.folder) {
            Ok(asked) => asked,
            Err(why) => return Said::no(MISTAKE, why),
        };
        if let Err(why) = self.fill_in(&call, asked.spec, &mut asked.input).await {
            return Said::no(MISTAKE, why);
        }
        let input = Value::Object(asked.input);
        if let Err(why) = crate::tools::check_input(asked.spec, &input) {
            let why = in_our_words(&why);
            return Said::no(MISTAKE, format!("{why}\n{}", words::usage(asked.spec)));
        }
        if asked.dry_run {
            let would = server.what_would_happen(token, asked.spec, &input).await;
            return Said {
                text: show::plain(&would),
                data: would,
                ..Said::default()
            };
        }
        let name = asked.spec.full_name();
        let running = SAID_YES.scope(typed.yes.clone(), call.tool(&name, &input));
        let answer = FRESH.scope(asked.fresh, running).await;
        self.remember_page(token, asked.spec, &input, &answer);
        said(answer)
    }

    fn remember_page(&self, token: &str, spec: &ActionSpec, input: &Value, answer: &Answer) {
        if spec.domain != "browser" || answer.failed {
            return;
        }
        let mut tabs = lock(&self.tabs);
        if spec.action == "close" {
            if tabs.get(token).map(String::as_str) == input["tabId"].as_str() {
                tabs.remove(token);
            }
        } else if let Some(tab) = answer.data["tabId"].as_str() {
            tabs.insert(token.to_owned(), tab.to_owned());
        }
    }

    fn last_page(&self, token: &str) -> Result<String, String> {
        lock(&self.tabs)
            .get(token)
            .cloned()
            .ok_or_else(|| "No page is open yet. Open one with: misty open <address>".to_owned())
    }

    /// Puts in what the agent left out, and turns names into IDs.
    async fn fill_in(
        &self,
        call: &Call<'_>,
        spec: &ActionSpec,
        input: &mut Map<String, Value>,
    ) -> Result<(), String> {
        let needs = |field: &str| spec.required_fields.contains(&field);
        if needs("tabId") && !input.contains_key("tabId") {
            input.insert("tabId".to_owned(), json!(self.last_page(call.token)?));
        }
        let said = |input: &Map<String, Value>, field: &str| {
            input
                .get(field)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|said| !said.is_empty())
                .map(str::to_owned)
        };
        let space = match said(input, "spaceId") {
            Some(space) if looks_like_an_id(&space) => Some(space),
            Some(space) => {
                let found = call
                    .named("spaces.list", json!({}), "spaceId", "Space", &space)
                    .await?;
                Some(found.unwrap_or(space))
            }
            None if needs("spaceId") => Some(self.usual_space(call).await?),
            None => None,
        };
        if let Some(space) = &space {
            input.insert("spaceId".to_owned(), json!(space));
        }
        for field in spec.allowed_fields {
            let Some((what, list)) = list_of(spec, field) else {
                continue;
            };
            let Some(name) = said(input, field).filter(|name| !looks_like_an_id(name)) else {
                continue;
            };
            let in_space = list.starts_with("teams.") || list.starts_with("spaces.");
            let given = match &space {
                Some(space) if in_space => json!({ "spaceId": space }),
                _ => json!({}),
            };
            // Without the list the tool itself says what is wrong.
            if let Some(id) = call.named(list, given, field, what, &name).await? {
                input.insert((*field).to_owned(), json!(id));
            }
        }
        Ok(())
    }

    /// The Space the chat is in, or the only one there is.
    async fn usual_space(&self, call: &Call<'_>) -> Result<String, String> {
        let own = call
            .server
            .view_of(call.token)
            .map(|view| view.space_id)
            .filter(|space| !space.is_empty());
        if let Some(space) = own {
            return Ok(space);
        }
        let answer = call.tool("spaces.list", &json!({})).await;
        if answer.failed {
            return Err(in_our_words(&answer.text));
        }
        let rows = answer.data["spaces"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        match rows.as_slice() {
            [only] => id_of(only, "spaceId")
                .map(str::to_owned)
                .ok_or_else(|| "The Space has no ID.".to_owned()),
            [] => Err("There is no Space this chat can use.".to_owned()),
            _ => Err(format!(
                "Say which Space with --space: {}.",
                listed(&rows, "spaceId", false)
            )),
        }
    }

    /// Waits until the person has signed in on the page, and then gives what the page says.
    async fn sign_in(&self, call: &Call<'_>, rest: &[String], as_tool: bool) -> Said {
        let mut tab = None;
        let mut why = Vec::new();
        let mut words = rest.iter();
        while let Some(word) = words.next() {
            match word.as_str() {
                "--tab" => tab = words.next().cloned(),
                "--why" | "--json" => {}
                word => why.push(word.to_owned()),
            }
        }
        let tab = match tab.map_or_else(|| self.last_page(call.token), Ok) {
            Ok(tab) => tab,
            Err(why) => return Said::no(MISTAKE, why),
        };
        let page = json!({ "tabId": tab });
        let began = Instant::now();
        let mut told = false;
        loop {
            let answer = call.tool("browser.read", &page).await;
            let needs = answer.data["needsSignIn"] == true;
            if !answer.failed && !needs {
                return said(answer);
            }
            // While the person has the page, every step on it is refused. They are signing in.
            let taken = told && answer.failed && answer.text.contains(TAKEN_OVER);
            if !needs && !taken {
                return Said::no(FAILED, in_our_words(&answer.text));
            }
            if !told {
                told = true;
                let address = answer.data["url"].as_str().unwrap_or_default();
                let site = crate::tools::extract_host(address);
                let site = if site.is_empty() {
                    "a page".to_owned()
                } else {
                    site
                };
                let body = match why.join(" ") {
                    why if why.is_empty() => "Sign in on the page beside the chat.".to_owned(),
                    why => why,
                };
                let note = json!({ "title": format!("Sign in to {site} to go on"), "body": body });
                // The page itself shows beside the chat, so the note is only a help.
                let _ = call.tool("app.notify", &note).await;
            }
            if as_tool && began.elapsed() > SIGN_IN_WAIT_OF_A_TOOL {
                return Said::no(
                    WAITS,
                    "Nobody has signed in yet. Run the same command again to go on waiting, or tell the person what you need the page for, and stop.",
                );
            }
            if began.elapsed() > SIGN_IN_WAIT {
                return Said::no(
                    FAILED,
                    "Nobody signed in. Tell the person what you need the page for, and stop.",
                );
            }
            tokio::select! {
                () = tokio::time::sleep(SIGN_IN_LOOK) => {}
                () = crate::host::mcp::mcp_server::wait_caller_gone() => {
                    return Said::no(FAILED, CHAT_OVER);
                }
            }
        }
    }
}

fn said(answer: Answer) -> Said {
    if answer.failed {
        let text = in_our_words(&answer.text);
        let why = match answer.data["status"].as_str() {
            Some("refused") => return Said::no(REFUSED, text),
            Some(CONFIRM) => {
                return Said {
                    ask: Some(answer.text),
                    why: CONFIRM,
                    ..Said::no(REFUSED, text)
                };
            }
            Some("unavailable") => "unavailable",
            Some("unknown") => "unknown",
            _ => "failed",
        };
        return Said {
            why,
            ..Said::no(FAILED, text)
        };
    }
    if answer.data["status"] == "waiting_for_owner" {
        return Said::no(WAITS, in_our_words(&answer.text));
    }
    let mut data = answer.data;
    if data["needsSignIn"] == true {
        data["next"] = json!("Misty can't show you this page until the person signs in. If you need it, run: misty sign-in \"why you need it\"");
        if let Some(parts) = data.as_object_mut() {
            parts.remove("message");
        }
    }
    Said {
        text: show::plain(&data),
        data,
        pictures: answer.pictures,
        ..Said::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_finds_its_id_and_a_wrong_one_says_what_there_is() {
        let rows = [
            json!({ "id": "team_1", "name": "Web", "key": "WEB" }),
            json!({ "id": "team_2", "name": "Phone" }),
            json!({ "id": "team_3", "name": "phone" }),
        ];
        assert_eq!(pick(&rows, "teamId", "team", "web").unwrap(), "team_1");
        assert_eq!(pick(&rows, "teamId", "team", "team_2").unwrap(), "team_2");
        assert!(pick(&rows, "teamId", "team", "Phone")
            .unwrap_err()
            .contains("team_3"));
        assert!(pick(&rows, "teamId", "team", "Ops")
            .unwrap_err()
            .contains("Web, Phone"));
    }

    #[test]
    fn every_answer_for_programs_has_the_same_shape() {
        let read = |said: Said| serde_json::from_str::<Value>(&said.for_programs().text).unwrap();
        let list = Said {
            data: json!({ "teams": [] }),
            ..Said::ok("no teams")
        };
        assert_eq!(read(list), json!({ "ok": true, "result": { "teams": [] } }));
        assert_eq!(
            read(Said::ok("x")),
            json!({ "ok": true, "result": { "text": "x" } })
        );
        for (code, word) in [
            (FAILED, "failed"),
            (MISTAKE, "usage"),
            (WAITS, "waiting"),
            (REFUSED, "refused"),
        ] {
            let error = json!({ "code": word, "message": "why" });
            assert_eq!(
                read(Said::no(code, "why")),
                json!({ "ok": false, "error": error })
            );
        }
    }

    #[test]
    fn a_question_is_passed_on_as_it_is() {
        let answer = |status: &str| Answer {
            data: json!({ "status": status }),
            text: "Delete Design?".to_owned(),
            failed: true,
            pictures: Vec::new(),
        };
        let asked = said(answer(CONFIRM));
        assert_eq!((asked.code, asked.why), (REFUSED, CONFIRM));
        assert_eq!(asked.ask.as_deref(), Some("Delete Design?"));
        assert_eq!(said(answer("refused")).code, REFUSED);
        assert!(said(answer("refused")).ask.is_none());
        assert_eq!(said(answer("unknown")).why, "unknown");
    }

    #[test]
    fn messages_name_the_command_and_leave_other_words_alone() {
        assert_eq!(
            in_our_words("Use browser_open. Not foo_bar, and not my_browser_open."),
            "Use `misty browser open`. Not foo_bar, and not my_browser_open."
        );
    }

    #[test]
    fn every_command_in_the_guide_is_real() {
        for line in GUIDE.lines().filter(|line| line.starts_with("  misty ")) {
            let words: Vec<String> = line
                .split_whitespace()
                .skip(1)
                .map(|word| word.trim_matches('"').to_owned())
                .collect();
            assert!(words::action_of(&words).is_ok(), "{line}");
        }
    }
}
