//! `misty`, as an agent uses it in its chat: one short command for everything Misty can do. It decides nothing itself.
//! Every command becomes a call to one of Misty's tools, so permits, the owner's answers and Stop hold as for any other.
//! When the person has to answer or sign in, the command waits for them and goes on.

#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "runs in the agent's own shell, and only saves pictures of pages in the temporary folder"
)]
pub(crate) mod client;
mod show;
mod words;

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use misty_core::protocol::agent_runs::TAKEN_OVER;
use serde_json::{json, Map, Value};
use tokio::sync::watch;

use crate::host::mcp::mcp_server::{
    offered, split_tool_name, HostMcpServer, CALLER_GONE, PROGRESS_REPORTER,
};
use crate::tools::{catalog, ActionSpec};

pub(crate) const GUIDE: &str = include_str!("guide.md");

/// Agent programs give up on a shell command after two minutes, so a longer wait is handed back before that.
const HAND_BACK: Duration = Duration::from_secs(90);
/// How often a waiting command looks whether its agent still listens.
const LOOK: Duration = Duration::from_secs(1);
const SIGN_IN_LOOK: Duration = Duration::from_secs(3);
const SIGN_IN_WAIT: Duration = Duration::from_secs(30 * 60);
/// How long an answer nobody fetched is kept.
const KEEP_WAITING: Duration = Duration::from_secs(40 * 60);

const FAILED: i32 = 1;
const MISTAKE: i32 = 2;
const WAITS: i32 = 3;

const CHAT_OVER: &str = "Misty's commands work only while this chat is answering.";

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the command prints.
#[derive(Debug, Default)]
pub(crate) struct Said {
    text: String,
    code: i32,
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
            ..Self::default()
        }
    }

    pub(crate) fn wire(&self) -> Value {
        json!({
            "text": self.text,
            "code": self.code,
            "pictures": self.pictures.iter()
                .map(|(data, kind)| json!({ "data": data, "type": kind }))
                .collect::<Vec<_>>(),
        })
    }
}

/// What an agent typed.
pub(crate) struct Typed {
    pub words: Vec<String>,
    pub input: Option<String>,
    pub folder: String,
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
        if typed.words.first().is_some_and(|word| word == "wait") {
            let id = typed.words.get(1).map(String::as_str);
            return match self.take_waiting(token, id) {
                Some((id, work)) => self.follow(work, Some(id), listens),
                None => Said::ok("Nothing is waiting."),
            };
        }
        let (tell, said) = std::sync::mpsc::channel();
        let (gone, is_gone) = watch::channel(false);
        let (me, for_token) = (Arc::clone(self), token.to_owned());
        self.runtime.spawn(async move {
            let answer = CALLER_GONE
                .scope(
                    is_gone,
                    PROGRESS_REPORTER.scope(None, me.answer(&for_token, &typed)),
                )
                .await;
            let _ = tell.send(answer);
        });
        let work = Arc::new(Work {
            token: token.to_owned(),
            run,
            said: Mutex::new(said),
            gone,
        });
        self.follow(work, None, listens)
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
            if began.elapsed() >= HAND_BACK {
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
        let Some(server) = self.server.upgrade() else {
            return Said::no(FAILED, CHAT_OVER);
        };
        let call = Call {
            server: &server,
            token,
        };
        let asks_help = |word: &String| matches!(word.as_str(), "--help" | "-h");
        let first = typed.words.first().map(String::as_str);
        if matches!(first, None | Some("help" | "guide")) || typed.words.iter().any(asks_help) {
            let about: Vec<String> = typed
                .words
                .iter()
                .filter(|word| !asks_help(word) && !matches!(word.as_str(), "help" | "guide"))
                .cloned()
                .collect();
            return help(&call, &about);
        }
        if first == Some("sign-in") {
            return self.sign_in(&call, &typed.words[1..]).await;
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
        let answer = call.tool(&asked.spec.full_name(), &input).await;
        self.remember_page(token, asked.spec, &input, &answer);
        said(answer, asked.as_json)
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
            Some(space) => match call.rows("spaces.list", json!({})).await {
                Some(rows) => Some(pick(&rows, "spaceId", "Space", &space)?),
                None => Some(space),
            },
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
            if let Some(rows) = call.rows(list, given).await {
                input.insert((*field).to_owned(), json!(pick(&rows, field, what, &name)?));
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
    async fn sign_in(&self, call: &Call<'_>, rest: &[String]) -> Said {
        let mut tab = None;
        let mut why = Vec::new();
        let mut words = rest.iter();
        while let Some(word) = words.next() {
            match word.as_str() {
                "--tab" => tab = words.next().cloned(),
                "--why" => {}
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
                return said(answer, false);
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

fn said(answer: Answer, as_json: bool) -> Said {
    if answer.failed {
        return Said::no(FAILED, in_our_words(&answer.text));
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
        text: if as_json {
            data.to_string()
        } else {
            show::plain(&data)
        },
        code: 0,
        pictures: answer.pictures,
    }
}

fn help(call: &Call<'_>, about: &[String]) -> Said {
    let Some(view) = call.server.view_of(call.token) else {
        return Said::no(FAILED, CHAT_OVER);
    };
    let all: Vec<&ActionSpec> = catalog()
        .iter()
        .filter(|spec| offered(spec, &view))
        .collect();
    if about.is_empty() {
        let mut text = format!("{}\nEvery command:\n", GUIDE.trim_end());
        let mut domain = "";
        for spec in all {
            if spec.domain != domain {
                if !domain.is_empty() {
                    text.push('\n');
                }
                domain = spec.domain;
                text.push_str(&format!("  misty {domain}:"));
            }
            text.push_str(&format!(" {}", spec.action.replace('_', "-")));
        }
        text.push_str(
            "\n\nOn a computer with Misty's own code, `misty` also runs its tools, such as misty doctor and misty server logs.",
        );
        return Said::ok(text);
    }
    if about.len() == 1 && words::is_domain(&about[0]) {
        let lines: Vec<String> = all
            .iter()
            .filter(|spec| spec.domain == about[0])
            .map(|spec| format!("{}\n    {}", words::usage(spec), spec.summary))
            .collect();
        return Said::ok(lines.join("\n"));
    }
    match words::action_of(about) {
        Ok((spec, _)) => Said::ok(words::help_for(spec)),
        Err(why) => Said::no(MISTAKE, why),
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
