//! `misty mcp …`: every MCP server set up on this computer, for an agent that has none of them in its own files.
//!
//! The servers are the ones added in Misty and the ones the owner's own agent programs have for all their work. A server
//! that came with a folder is never started from here, since its files may be someone else's.
//! A connection is opened when it is first used, and stays while the chat works and for a short while after. A server's
//! keys go to that server and nowhere else. What a server says is text from outside, whatever it claims about itself.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use misty_core::storage::store::Store;
use serde_json::{json, Map, Value};
use url::Url;
use zeroize::Zeroizing;

use super::cache::wants_fresh;
use super::client::{Client, How, Target, Trouble};
use super::dispatch::{fact, str_field, texts};
use super::{lock, report_progress, DispatchOutput, HostMcpRun, HostMcpServer, ImageAttachment};
use crate::engine::redact::{clip, redact_secrets};
use crate::host::bots::bot_jobs::RecordedFact;
use crate::host::mcp::mcp_call::{blocking, change_sent};
use crate::starts::config::mcp::MISTY_SERVER_NAME;
use crate::starts::config::support;
use crate::starts::mcp_manage::{self as managed, ManagedServerRow, SealedServerSecrets};
use crate::tools::McpStep;

/// Names Misty itself among the agents a server is for, so that it is in none of their own files.
const FOR_MISTY: &str = "misty";
const VAULT: &str = "misty.workflows";

const LIST_TIME: Duration = Duration::from_secs(30);
const CALL_TIME: Duration = Duration::from_secs(5 * 60);
/// `mcp list` tries every server at once, and one that is slow is only said to be.
const CHECK_TIME: Duration = Duration::from_secs(20);
const KEEP_TOOLS: Duration = Duration::from_secs(10 * 60);
const KEEP_RESOURCES: Duration = Duration::from_secs(5 * 60);

/// Unused for this long, a connection is closed: while its chat works, and once it is done.
const IDLE_AT_WORK: Duration = Duration::from_secs(30 * 60);
const IDLE_AFTER: Duration = Duration::from_secs(3 * 60);
const SWEEP: Duration = Duration::from_secs(30);

const MOST_TEXT: usize = 100_000;
const MOST_PICTURES: usize = 8;
const ABOUT_A_TOOL: usize = 240;
const MOST_ROWS: usize = 400;

/// Where a server was set up.
enum Kind {
    Misty(ManagedServerRow),
    /// In the files of one of the agents' own programs, as it is written there.
    Theirs(Value),
}

struct Server {
    id: String,
    name: String,
    place: &'static str,
    on: bool,
    kind: Kind,
}

/// One open connection. Calls to it wait for each other.
struct Line {
    client: tokio::sync::Mutex<Option<Client>>,
    used: Mutex<Instant>,
    /// Its chat is answering now.
    at_work: AtomicBool,
}

/// The connections that are open, each for one chat and one server.
#[derive(Default)]
pub(super) struct Lines {
    open: Mutex<HashMap<(String, String), Arc<Line>>>,
    sweeping: AtomicBool,
}

impl Lines {
    fn line(self: &Arc<Self>, chat: &str, server: &str) -> Arc<Line> {
        let line = {
            let mut open = lock(&self.open);
            let line = open
                .entry((chat.to_owned(), server.to_owned()))
                .or_insert_with(|| {
                    Arc::new(Line {
                        client: tokio::sync::Mutex::default(),
                        used: Mutex::new(Instant::now()),
                        at_work: AtomicBool::new(true),
                    })
                });
            Arc::clone(line)
        };
        *lock(&line.used) = Instant::now();
        line.at_work.store(true, Ordering::SeqCst);
        if !self.sweeping.swap(true, Ordering::SeqCst) {
            let me = Arc::downgrade(self);
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(SWEEP).await;
                    if me.upgrade().is_none_or(|me| me.sweep()) {
                        return;
                    }
                }
            });
        }
        line
    }

    /// Closes what nobody used for a while. Says whether none is left.
    fn sweep(&self) -> bool {
        let mut open = lock(&self.open);
        open.retain(|_, line| {
            let most = if line.at_work.load(Ordering::SeqCst) {
                IDLE_AT_WORK
            } else {
                IDLE_AFTER
            };
            // Another holder is using it now.
            Arc::strong_count(line) > 1 || lock(&line.used).elapsed() < most
        });
        let none = open.is_empty();
        if none {
            self.sweeping.store(false, Ordering::SeqCst);
        }
        none
    }

    /// The chat has answered. Its connections wait a little for the next message.
    pub(super) fn rest(&self, chat: &str) {
        for ((of, _), line) in lock(&self.open).iter() {
            if of == chat {
                *lock(&line.used) = Instant::now();
                line.at_work.store(false, Ordering::SeqCst);
            }
        }
    }

    fn close(&self, goes: impl Fn(&str, &str) -> bool) {
        lock(&self.open).retain(|(chat, server), _| !goes(chat, server));
    }
}

fn store() -> Result<Store, String> {
    crate::starts::kept::store()
        .ok_or_else(|| "Misty's list of MCP servers can't be opened right now.".to_owned())
}

/// The servers in one program's file. A file that isn't there or can't be read has none.
fn theirs(agent: &str, place: &'static str, file: &std::path::Path, list: &str) -> Vec<Server> {
    let Ok(text) = misty_core::files::fs::read_to_string(file) else {
        return Vec::new();
    };
    let all: Option<Value> = if file.extension().is_some_and(|ending| ending == "toml") {
        toml::from_str(&text).ok()
    } else {
        serde_json::from_str(&text).ok()
    };
    let servers = match all {
        Some(Value::Object(mut parts)) => parts.remove(list),
        _ => None,
    };
    let Some(Value::Object(servers)) = servers else {
        return Vec::new();
    };
    servers
        .into_iter()
        .filter(|(name, _)| !name.eq_ignore_ascii_case(MISTY_SERVER_NAME))
        .map(|(name, entry)| Server {
            id: format!("{agent}:{name}"),
            name,
            place,
            on: entry["enabled"] != false && entry["disabled"] != true,
            kind: Kind::Theirs(entry),
        })
        .collect()
}

/// Every server on this computer. Blocks.
fn all_servers() -> Result<Vec<Server>, String> {
    let rows = managed::load_managed_rows(&store()?)?;
    let mut all: Vec<Server> = rows
        .into_iter()
        .map(|row| Server {
            id: format!("managed:{}", row.id),
            name: row.name.clone(),
            place: "Misty",
            on: row.enabled,
            kind: Kind::Misty(row),
        })
        .collect();
    let own = support::claude_home().join(".claude.json");
    let claude = if misty_core::files::fs::is_file(&own) {
        own
    } else {
        support::home_dir().join(".claude.json")
    };
    let codex = support::codex_home().join("config.toml");
    let grok = support::engine_home(Some("GROK_HOME"), ".grok").join("config.toml");
    all.extend(theirs("claude", "Claude Code", &claude, "mcpServers"));
    all.extend(theirs("codex", "Codex", &codex, "mcp_servers"));
    all.extend(theirs("grok", "Grok", &grok, "mcp_servers"));
    let shared = support::engine_home(None, ".gemini").join("config/mcp_config.json");
    let agy = support::engine_home(Some("ANTIGRAVITY_HOME"), ".gemini/antigravity-cli")
        .join("config/mcp_config.json");
    let mut in_agy = theirs("agy", "Antigravity", &shared, "mcpServers");
    if in_agy.is_empty() {
        in_agy = theirs("agy", "Antigravity", &agy, "mcpServers");
    }
    all.extend(in_agy);
    Ok(all)
}

/// The server a name or ID means. Of several with one name, the first that is on.
fn pick(all: Vec<Server>, said: &str) -> Result<Server, String> {
    let said = said.trim();
    let names: Vec<String> = all.iter().map(|server| server.name.clone()).collect();
    let mut fitting: Vec<Server> = all
        .into_iter()
        .filter(|server| server.id == said || server.name.eq_ignore_ascii_case(said))
        .collect();
    fitting.sort_by_key(|server| !server.on);
    let first = fitting.into_iter().next();
    first.ok_or_else(|| {
        if names.is_empty() {
            format!("There is no MCP server called \"{said}\", and none is set up here.")
        } else {
            let names = names.join(", ");
            format!("There is no MCP server called \"{said}\". There is: {names}.")
        }
    })
}

/// A server as it may be used now.
fn usable(said: &str) -> Result<Server, String> {
    let server = pick(all_servers()?, said)?;
    if server.on {
        Ok(server)
    } else {
        Err(format!(
            "The MCP server {} is turned off in {}.",
            server.name, server.place
        ))
    }
}

/// The tools of it the owner turned off, for every agent or for this one.
fn turned_off(server: &Server, provider: &str) -> Result<Vec<String>, String> {
    let rows = managed::load_all_disabled_rows(&store()?)?;
    Ok(rows
        .into_iter()
        .filter(|row| {
            row.server_key == server.id || row.server_name.eq_ignore_ascii_case(&server.name)
        })
        .filter(|row| row.engine.is_empty() || row.engine == provider)
        .map(|row| row.tool_name)
        .collect())
}

/// The name a key is kept under in this computer's vault. The server's own ID is in it, so that a server never gets a
/// key that was saved for something else.
fn vault_name(id: &str, key: &str) -> String {
    let plain = |text: &str| -> String {
        text.chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect()
    };
    let id: String = plain(id.trim_start_matches("srv_")).replace('_', "");
    format!("MCP_{}_{}", clip(&id, 12), plain(key))
}

fn from_vault(id: &str, key: &str) -> Option<String> {
    let name = format!("secret:{}", vault_name(id, key));
    let found = misty_core::storage::keychain::load(VAULT, &name).ok()?;
    found.filter(|value| !value.trim().is_empty())
}

/// The values of these keys, from the app or from what the owner entered on a card.
fn keys(
    row: &ManagedServerRow,
    names: &[String],
    sealed: impl IntoIterator<Item = (String, String)>,
) -> Result<Vec<(String, String)>, String> {
    let mut found: Vec<(String, String)> = sealed.into_iter().collect();
    for name in names {
        if found
            .iter()
            .any(|(known, _)| known.eq_ignore_ascii_case(name))
        {
            continue;
        }
        let value = from_vault(&row.id, name).ok_or_else(|| {
            format!(
                "The MCP server {} still needs its key {name}. The owner enters it on its card in the chat, or in Hub › Extensions.",
                row.name
            )
        })?;
        found.push((name.clone(), value));
    }
    Ok(found)
}

fn with_scheme(token: &str) -> String {
    let token = token.trim();
    if token.contains(' ') {
        token.to_owned()
    } else {
        format!("Bearer {token}")
    }
}

/// What may never be shown of these values: each whole, and what comes after a word such as `Bearer`.
fn hide<'a>(values: impl Iterator<Item = &'a str>) -> Vec<Zeroizing<String>> {
    let mut hidden = Vec::new();
    for value in values {
        let value = value.trim();
        hidden.push(Zeroizing::new(value.to_owned()));
        if let Some((_, rest)) = value.split_once(' ') {
            hidden.push(Zeroizing::new(rest.trim().to_owned()));
        }
    }
    // The longest first, or a part of one would be left over.
    hidden.sort_by_key(|value| std::cmp::Reverse(value.len()));
    hidden
}

fn pairs(entry: &Value) -> Vec<(String, String)> {
    let parts = entry.as_object().into_iter().flatten();
    parts
        .filter_map(|(name, value)| {
            let value = match value {
                Value::String(text) => filled(text),
                Value::Number(_) | Value::Bool(_) => value.to_string(),
                _ => return None,
            };
            Some((name.clone(), value))
        })
        .collect()
}

/// Puts in `${NAME}` and `${NAME:-otherwise}` from the environment, as the agents' own programs do.
fn filled(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, from)) = rest.split_once("${") {
        out.push_str(before);
        let Some((name, after)) = from.split_once('}') else {
            out.push_str("${");
            rest = from;
            break;
        };
        let (name, otherwise) = name.split_once(":-").unwrap_or((name, ""));
        let value = std::env::var(name).ok().filter(|value| !value.is_empty());
        out.push_str(value.as_deref().unwrap_or(otherwise));
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Whether the value of a variable looks like a key, going by its name and by itself.
fn is_key(name: &str, value: &str) -> bool {
    let name = name.to_uppercase();
    [
        "KEY",
        "TOKEN",
        "SECRET",
        "PASS",
        "AUTH",
        "CREDENTIAL",
        "COOKIE",
    ]
    .iter()
    .any(|part| name.contains(part))
        || redact_secrets(value) != value
        || (value.contains("://") && value.contains('@'))
}

fn address_of(entry: &Value) -> Option<&str> {
    ["url", "serverUrl", "httpUrl"]
        .iter()
        .find_map(|name| entry[*name].as_str())
        .filter(|url| !url.trim().is_empty())
}

/// How one of the agents' own servers is reached.
fn their_target(entry: &Value) -> Target {
    if let Some(url) = address_of(entry) {
        let mut headers = pairs(&entry["headers"]);
        headers.extend(pairs(&entry["http_headers"]));
        let from_env = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
        let named = entry["env_http_headers"].as_object().into_iter().flatten();
        headers.extend(
            named.filter_map(|(header, name)| Some((header.clone(), from_env(name.as_str()?)?))),
        );
        if let Some(token) = entry["bearer_token_env_var"].as_str().and_then(from_env) {
            headers.push(("Authorization".to_owned(), with_scheme(&token)));
        }
        return Target {
            hidden: hide(headers.iter().map(|(_, value)| value.as_str())),
            how: How::Address {
                url: filled(url),
                headers,
                stream: entry["type"] == "sse",
            },
        };
    }
    let mut argv = vec![filled(entry["command"].as_str().unwrap_or_default())];
    argv.extend(texts(entry, "args").iter().map(|arg| filled(arg)));
    let env = pairs(&entry["env"]);
    let secret = env.iter().filter(|(name, value)| is_key(name, value));
    let given = argv.windows(2).filter(|two| names_a_key(&two[0]));
    let secret = secret
        .map(|(_, value)| value.as_str())
        .chain(given.map(|two| two[1].as_str()));
    Target {
        hidden: hide(secret),
        how: How::Program {
            argv,
            folder: entry["cwd"].as_str().map(str::to_owned),
            env,
        },
    }
}

impl Server {
    /// Everything needed to reach it, with its keys. Blocks for a moment.
    async fn target(&self, account: &str) -> Result<Target, String> {
        let row = match &self.kind {
            Kind::Theirs(entry) => return Ok(their_target(entry)),
            Kind::Misty(row) => row,
        };
        let SealedServerSecrets {
            bearer_token,
            headers,
            env,
        } = blocking(|| managed::load_sealed_secrets(&row.id))?;
        let Some(url) = row.url.as_deref().filter(|url| !url.trim().is_empty()) else {
            let env = blocking(|| keys(row, &row.env_keys, env))?;
            let mut argv = vec![row.command.clone().unwrap_or_default()];
            argv.extend(row.args.iter().cloned());
            return Ok(Target {
                hidden: hide(env.iter().map(|(_, value)| value.as_str())),
                how: How::Program {
                    argv,
                    folder: None,
                    env,
                },
            });
        };
        let mut headers = blocking(|| keys(row, &row.header_keys, headers))?;
        for (name, value) in &mut headers {
            if name.eq_ignore_ascii_case("authorization") {
                *value = with_scheme(value);
            }
        }
        let token = match row.auth_mode.as_str() {
            "bearer" => bearer_token.filter(|token| !token.trim().is_empty()),
            "oauth" => managed::oauth_bearer_for_url(account, url).await,
            _ => None,
        };
        if matches!(row.auth_mode.as_str(), "bearer" | "oauth") && token.is_none() {
            return Err(format!(
                "The MCP server {} needs a sign-in. The owner does that in Hub › Extensions.",
                self.name
            ));
        }
        if let Some(token) = token {
            headers.push(("Authorization".to_owned(), with_scheme(&token)));
        }
        Ok(Target {
            hidden: hide(headers.iter().map(|(_, value)| value.as_str())),
            how: How::Address {
                url: url.to_owned(),
                headers,
                stream: row.transport == "sse",
            },
        })
    }

    /// What runs it, without anything that could be a key: a program by its name, an address by its site.
    fn runs(&self) -> (&'static str, String) {
        let (url, program) = match &self.kind {
            Kind::Misty(row) => (row.url.as_deref(), row.command.as_deref()),
            Kind::Theirs(entry) => (address_of(entry), entry["command"].as_str()),
        };
        if let Some(url) = url.filter(|url| !url.trim().is_empty()) {
            let site = Url::parse(url).ok();
            let site = site.as_ref().and_then(Url::host_str).unwrap_or("?");
            return ("site", site.to_owned());
        }
        let program = program.unwrap_or("?").trim();
        let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
        ("program", clip(name, 80))
    }

    fn says(&self, why: &str) -> String {
        format!("MCP server {}: {why}", self.name)
    }
}

/// A new server, as it was asked for. Its keys are only named.
struct New {
    name: String,
    how: NewHow,
    keys: Vec<String>,
}

enum NewHow {
    Program(Vec<String>),
    Address(Url),
}

/// Words of a command the way a person can read them, each one whole.
fn shown(argv: &[String]) -> String {
    let word = |word: &String| {
        let plain = |c: char| c.is_ascii_alphanumeric() || "-_./:=@,+%~".contains(c);
        if !word.is_empty() && word.chars().all(plain) {
            word.clone()
        } else {
            format!("{word:?}")
        }
    };
    argv.iter().map(word).collect::<Vec<_>>().join(" ")
}

const NO_KEYS: &str =
    "A key can't be in here. Name it in secretNames instead, and the owner enters it.";

fn names_a_key(flag: &str) -> bool {
    let flag = flag.to_lowercase();
    let ends = [
        "token",
        "secret",
        "password",
        "apikey",
        "api-key",
        "api_key",
        "access-key",
    ];
    flag.starts_with('-') && ends.iter().any(|end| flag.ends_with(end))
}

fn read_new(args: &Value) -> Result<New, String> {
    let name = str_field(args, "server").to_owned();
    let fits = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if name.is_empty() || name.len() > 64 || !name.chars().all(fits) || name.starts_with('-') {
        return Err("The name takes up to 64 letters, digits, - and _.".to_owned());
    }
    if name.eq_ignore_ascii_case(MISTY_SERVER_NAME) {
        return Err("That name is Misty's own.".to_owned());
    }
    let keys = texts(args, "secretNames");
    let key_fits = |key: &String| {
        !key.is_empty()
            && key.len() <= 128
            && key.chars().all(fits)
            && !key.starts_with(|c: char| c.is_ascii_digit())
    };
    if keys.len() > 16 || !keys.iter().all(key_fits) {
        return Err("secretNames are names such as API_KEY, and never the keys.".to_owned());
    }
    if keys.iter().any(|key| redact_secrets(key) != *key) {
        return Err(NO_KEYS.to_owned());
    }
    let argv = texts(args, "argv");
    let url = str_field(args, "url");
    let how = match (argv.is_empty(), url.is_empty()) {
        (false, true) => {
            let odd = |word: &String| word.chars().any(char::is_control) || word.len() > 4096;
            if argv.len() > 128 || argv[0].trim().is_empty() || argv.iter().any(odd) {
                return Err("That isn't a command Misty can start.".to_owned());
            }
            let with_key = argv.iter().any(|word| redact_secrets(word) != *word)
                || argv
                    .windows(2)
                    .any(|two| names_a_key(&two[0]) && !two[1].starts_with('-'))
                || argv.iter().any(|word| {
                    word.split_once('=')
                        .is_some_and(|(flag, value)| names_a_key(flag) && !value.is_empty())
                });
            if with_key {
                return Err(NO_KEYS.to_owned());
            }
            NewHow::Program(argv)
        }
        (true, false) => {
            let wrong = "url is an address that starts with https://.";
            let address = Url::parse(url).map_err(|_| wrong.to_owned())?;
            let here = matches!(
                address.host_str(),
                Some("localhost" | "127.0.0.1" | "[::1]")
            );
            if url.len() > 2048
                || address.host_str().is_none()
                || !(address.scheme() == "https" || (address.scheme() == "http" && here))
            {
                return Err(wrong.to_owned());
            }
            let keyed = address
                .query_pairs()
                .any(|(name, value)| is_key(&name, &value));
            if !address.username().is_empty() || address.password().is_some() || keyed {
                return Err(NO_KEYS.to_owned());
            }
            NewHow::Address(address)
        }
        _ => return Err("Give either argv, the program that runs it, or url.".to_owned()),
    };
    Ok(New { name, how, keys })
}

/// What the owner is asked before a server is added. None when it can't be, which is then said without asking them.
pub(super) fn before_adding(args: &Value) -> Option<String> {
    let new = read_new(args).ok()?;
    let mut question = match &new.how {
        NewHow::Program(argv) => format!(
            "Add the MCP server \"{}\"? Misty will start this program on your computer, with your rights, when an agent uses it: {}",
            new.name,
            shown(argv)
        ),
        NewHow::Address(url) => format!(
            "Add the MCP server \"{}\"? Agents will send it what they ask it for, at {url}",
            new.name
        ),
    };
    if !new.keys.is_empty() {
        question.push_str(&format!(
            "\nYou enter its keys yourself afterwards: {}.",
            new.keys.join(", ")
        ));
    }
    Some(question)
}

/// The start of a text that is too long, and what to say about that.
fn cut(text: String) -> (String, Option<String>) {
    if text.len() <= MOST_TEXT {
        return (text, None);
    }
    let note = format!(
        "This is the start of {} characters. Ask for less at once.",
        text.chars().count()
    );
    (
        text[..text.floor_char_boundary(MOST_TEXT)].to_owned(),
        Some(note),
    )
}

/// What a tool or a resource gave, as text and pictures.
fn told(server: &str, parts: &[Value], data: Option<&Value>) -> DispatchOutput {
    let (mut texts, mut images, mut left_out) = (Vec::new(), Vec::new(), Vec::new());
    for part in parts {
        // A resource comes inside its part, or stands on its own.
        let held = part.get("resource").unwrap_or(part);
        let kind = held["mimeType"].as_str().unwrap_or_default();
        let bytes = part["data"].as_str().or_else(|| held["blob"].as_str());
        if let Some(text) = held["text"].as_str() {
            texts.push(text.to_owned());
        } else if let Some(bytes) = bytes {
            if kind.starts_with("image/") && images.len() < MOST_PICTURES {
                images.push(ImageAttachment {
                    data_base64: bytes.to_owned(),
                    mime_type: kind.to_owned(),
                });
            } else {
                let size = bytes.len() / 4 * 3;
                left_out.push(format!(
                    "{} of {size} bytes",
                    if kind.is_empty() { "a file" } else { kind }
                ));
            }
        } else if let Some(uri) = held["uri"].as_str() {
            texts.push(format!("See {uri}"));
        }
    }
    let text = texts.join("\n");
    let mut answer = Map::new();
    answer.insert("server".to_owned(), json!(server));
    let mut notes = Vec::new();
    let data = data.filter(|data| !data.is_null());
    // The text is most often the same thing once more.
    let again =
        data.is_some_and(|data| serde_json::from_str::<Value>(&text).ok().as_ref() == Some(data));
    if let Some(data) = data {
        let (whole, note) = cut(data.to_string());
        let data = if note.is_some() {
            json!(whole)
        } else {
            data.clone()
        };
        answer.insert("data".to_owned(), data);
        notes.extend(note);
    }
    if !text.is_empty() && !again {
        let (text, note) = cut(text);
        answer.insert("text".to_owned(), json!(text));
        notes.extend(note);
    }
    if !left_out.is_empty() {
        notes.push(format!(
            "Left out, since it can't be shown: {}.",
            left_out.join(", ")
        ));
    }
    if !notes.is_empty() {
        answer.insert("note".to_owned(), json!(notes.join(" ")));
    }
    DispatchOutput::with_images(Value::Object(answer), images)
}

fn one_line(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() > most {
        format!("{}…", clip(&text, most))
    } else {
        text
    }
}

/// What is asked of a server.
enum Ask<'a> {
    One(&'a str, Value, Duration),
    /// A list that comes in pages.
    All(&'a str, &'a str),
}

impl HostMcpServer {
    pub(super) async fn exec_mcp_step(
        &self,
        config: &HostMcpRun,
        step: McpStep,
        args: &Value,
    ) -> Result<DispatchOutput, String> {
        if !config.bot_over_it().is_empty() {
            return Err("Bots can't use the MCP servers of this computer.".to_owned());
        }
        let answer = match step {
            McpStep::Call => return self.mcp_call(config, args).await,
            McpStep::Read => return self.mcp_read(config, args).await,
            McpStep::List => self.mcp_list(config, args).await,
            McpStep::Tools => self.mcp_tools(config, args).await,
            McpStep::Resources => self.mcp_resources(config, args).await,
            McpStep::Add => self.mcp_add(config, args).await,
            McpStep::Remove => self.mcp_remove(config, args).await,
            McpStep::SetEnabled => self.mcp_set_enabled(config, args),
            McpStep::CacheList => Ok(self.exec_cache_list()),
            McpStep::CacheClear => Ok(self.exec_cache_clear(str_field(args, "query"))),
        };
        answer.map(DispatchOutput::json)
    }

    /// Asks a server one thing for this chat, on the connection the chat has with it. Only what changes nothing there
    /// is asked again when the connection was lost.
    async fn ask_mcp(
        &self,
        chat: &str,
        server: &Server,
        ask: &Ask<'_>,
        only_looks: bool,
    ) -> Result<Value, String> {
        let account = self.account();
        let mut again = true;
        loop {
            let target = server.target(&account).await?;
            let line = self
                .lines
                .line(chat, &format!("{} {:x}", server.id, target.mark()));
            let mut client = line.client.lock().await;
            if !client.as_mut().is_some_and(Client::is_alive) {
                *client = None;
                let opened = Client::open(target).await;
                *client = Some(opened.map_err(|why| server.says(why.text()))?);
            }
            let Some(open) = client.as_mut() else {
                continue;
            };
            // Dropped without an answer, it leaves in doubt whether it was done.
            let sent = (!only_looks).then(|| change_sent(false));
            let heard = match ask {
                Ask::One(method, params, most) => open.ask(method, params.clone(), *most).await,
                Ask::All(method, list) => open
                    .all(method, list, LIST_TIME)
                    .await
                    .map(|(rows, more)| json!({ "rows": rows, "more": more })),
            };
            *lock(&line.used) = Instant::now();
            let lost = matches!(heard, Err(Trouble::Lost(_)));
            if let Some(sent) = sent.filter(|_| !lost) {
                sent.answered();
            }
            let why = match heard {
                Ok(heard) => return Ok(heard),
                Err(why) => why,
            };
            if lost || matches!(why, Trouble::Expired) {
                *client = None;
                if again && (only_looks || !lost) {
                    again = false;
                    continue;
                }
            }
            return Err(server.says(why.text()));
        }
    }

    /// A list a server gives, from what was kept of it when that is new enough.
    async fn mcp_rows(
        &self,
        chat: &str,
        server: &Server,
        (method, list): (&str, &str),
        fresh: bool,
    ) -> Result<Vec<Value>, String> {
        let account = self.account();
        let mark = server.target(&account).await?.mark();
        let key = format!("{method} {} {mark:x}", server.id);
        let (place, kept) = self.cache.look(&account, key, fresh || wants_fresh());
        if let Some(Value::Array(rows)) = kept.map(|kept| kept.value) {
            return Ok(rows);
        }
        let heard = self
            .ask_mcp(chat, server, &Ask::All(method, list), true)
            .await?;
        let rows = heard["rows"].as_array().cloned().unwrap_or_default();
        let life = if list == "tools" {
            KEEP_TOOLS
        } else {
            KEEP_RESOURCES
        };
        let what = ("mcp", format!("{list} of {}", server.name));
        self.cache.keep(place, what, &heard["rows"], "", life);
        Ok(rows)
    }

    fn note_mcp(&self, config: &HostMcpRun, server: &str) {
        self.record_outside_read(&config.run_token, &format!("the MCP server {server}"));
    }

    async fn mcp_list(&self, config: &HostMcpRun, args: &Value) -> Result<Value, String> {
        let all = &blocking(all_servers)?;
        let fresh = args["fresh"] == true;
        // What is only looked at isn't kept open for the chat.
        let check = format!("list {}", uuid::Uuid::new_v4().simple());
        let chat = check.as_str();
        let checks = all.iter().map(|server| async move {
            let (kind, runs) = server.runs();
            let mut row = Map::new();
            row.insert("server".to_owned(), json!(server.name));
            row.insert("setUpIn".to_owned(), json!(server.place));
            row.insert(kind.to_owned(), json!(runs));
            if all.iter().filter(|other| other.name == server.name).count() > 1 {
                row.insert("id".to_owned(), json!(server.id));
            }
            let (answers, tools) = if !server.on {
                ("turned off".to_owned(), None)
            } else {
                let asked = self.mcp_rows(chat, server, ("tools/list", "tools"), fresh);
                match tokio::time::timeout(CHECK_TIME, asked).await {
                    Ok(Ok(tools)) => ("yes".to_owned(), Some(tools.len())),
                    Ok(Err(why)) => (one_line(&why, ABOUT_A_TOOL), None),
                    Err(_) => ("It is slow to answer.".to_owned(), None),
                }
            };
            row.insert("answers".to_owned(), json!(answers));
            if let Some(tools) = tools {
                row.insert("tools".to_owned(), json!(tools));
            }
            Value::Object(row)
        });
        let rows = futures_util::future::join_all(checks).await;
        self.lines.close(|of, _| of == chat);
        if rows
            .iter()
            .any(|row| row["answers"] != "yes" && row["answers"] != "turned off")
        {
            // A server writes some of these words itself.
            self.record_outside_read(&config.run_token, "an MCP server");
        }
        Ok(json!({ "servers": rows }))
    }

    async fn mcp_tools(&self, config: &HostMcpRun, args: &Value) -> Result<Value, String> {
        let server = blocking(|| usable(str_field(args, "server")))?;
        self.note_mcp(config, &server.name);
        let off = blocking(|| turned_off(&server, &config.provider))?;
        let fresh = args["fresh"] == true;
        let mut tools = self
            .mcp_rows(
                super::person::chat_of(config),
                &server,
                ("tools/list", "tools"),
                fresh,
            )
            .await?;
        tools.retain(|tool| {
            let name = tool["name"].as_str().unwrap_or_default();
            !name.is_empty() && !off.iter().any(|off| off == name)
        });
        let wanted = str_field(args, "tool");
        if !wanted.is_empty() {
            let tool = tools.iter().find(|tool| tool["name"] == wanted);
            let tool = tool.ok_or_else(|| {
                let names: Vec<&str> = tools
                    .iter()
                    .filter_map(|tool| tool["name"].as_str())
                    .collect();
                let names = one_line(&names.join(", "), 1500);
                format!("{} has no tool \"{wanted}\". It has: {names}.", server.name)
            })?;
            return Ok(json!({
                "server": server.name,
                "tool": tool["name"],
                "about": cut(tool["description"].as_str().unwrap_or_default().to_owned()).0,
                "takes": tool["inputSchema"],
                "saysItOnlyReads": tool["annotations"]["readOnlyHint"] == true,
            }));
        }
        let words = str_field(args, "query").to_lowercase();
        let fits = |tool: &&Value| {
            let text = format!("{} {}", tool["name"], tool["description"]).to_lowercase();
            words.split_whitespace().all(|word| text.contains(word))
        };
        let fitting: Vec<&Value> = tools.iter().filter(fits).collect();
        let rows: Vec<Value> = fitting
            .iter()
            .take(MOST_ROWS)
            .map(|tool| {
                let about = tool["description"].as_str().unwrap_or_default();
                json!({ "name": tool["name"], "about": one_line(about, ABOUT_A_TOOL) })
            })
            .collect();
        let mut answer = json!({
            "server": server.name,
            "tools": rows,
            "next": "See what one takes with --tool <name>.",
        });
        if fitting.len() > MOST_ROWS {
            answer["note"] = json!(format!(
                "These are {MOST_ROWS} of {}. Name what you look for with --query.",
                fitting.len()
            ));
        }
        Ok(answer)
    }

    async fn mcp_call(&self, config: &HostMcpRun, args: &Value) -> Result<DispatchOutput, String> {
        let server = blocking(|| usable(str_field(args, "server")))?;
        let tool = str_field(args, "tool");
        if blocking(|| turned_off(&server, &config.provider))?
            .iter()
            .any(|off| off == tool)
        {
            return Err(format!("The owner turned off {tool} of {}.", server.name));
        }
        let input = match &args["arguments"] {
            Value::Null => json!({}),
            input => input.clone(),
        };
        self.note_mcp(config, &server.name);
        report_progress(format!("Waiting for {}...", server.name)).await;
        let asked = json!({ "name": tool, "arguments": input });
        let ask = Ask::One("tools/call", asked, CALL_TIME);
        let chat = super::person::chat_of(config);
        let heard = self.ask_mcp(chat, &server, &ask, false).await?;
        let parts = heard["content"].as_array().cloned().unwrap_or_default();
        let output = told(&server.name, &parts, heard.get("structuredContent"));
        if heard["isError"] == true {
            let why = output.data["text"].as_str().unwrap_or("It gave no reason.");
            return Err(server.says(&clip(why, 4000)));
        }
        Ok(output)
    }

    async fn mcp_resources(&self, config: &HostMcpRun, args: &Value) -> Result<Value, String> {
        let server = blocking(|| usable(str_field(args, "server")))?;
        self.note_mcp(config, &server.name);
        let asked = ("resources/list", "resources");
        let found = self
            .mcp_rows(
                super::person::chat_of(config),
                &server,
                asked,
                args["fresh"] == true,
            )
            .await?;
        let rows: Vec<Value> = found
            .iter()
            .take(MOST_ROWS)
            .map(|one| {
                let name = one["title"].as_str().or_else(|| one["name"].as_str());
                let about = one["description"].as_str().unwrap_or_default();
                json!({
                    "uri": one["uri"],
                    "name": name,
                    "type": one["mimeType"],
                    "about": one_line(about, ABOUT_A_TOOL),
                })
            })
            .collect();
        let mut answer = json!({ "server": server.name, "resources": rows });
        if found.len() > MOST_ROWS {
            answer["note"] = json!(format!("These are {MOST_ROWS} of {}.", found.len()));
        }
        Ok(answer)
    }

    async fn mcp_read(&self, config: &HostMcpRun, args: &Value) -> Result<DispatchOutput, String> {
        let server = blocking(|| usable(str_field(args, "server")))?;
        self.note_mcp(config, &server.name);
        let asked = json!({ "uri": str_field(args, "uri") });
        let ask = Ask::One("resources/read", asked, LIST_TIME);
        let chat = super::person::chat_of(config);
        let heard = self.ask_mcp(chat, &server, &ask, true).await?;
        let parts = heard["contents"].as_array().cloned().unwrap_or_default();
        Ok(told(&server.name, &parts, None))
    }

    async fn mcp_add(&self, config: &HostMcpRun, args: &Value) -> Result<Value, String> {
        let new = read_new(args)?;
        let taken = blocking(all_servers)?;
        if taken
            .iter()
            .any(|one| one.name.eq_ignore_ascii_case(&new.name))
        {
            return Err(format!(
                "There is an MCP server called {} already.",
                new.name
            ));
        }
        let id = format!("srv_{}", uuid::Uuid::new_v4().simple());
        let none: &[String] = &[];
        let (transport, url, argv) = match &new.how {
            NewHow::Program(argv) => ("stdio", None, argv.as_slice()),
            NewHow::Address(url) => ("http", Some(url.to_string()), none),
        };
        let (env, headers) = if url.is_none() {
            (new.keys.as_slice(), none)
        } else {
            (none, new.keys.as_slice())
        };
        let list = |words: &[String]| json!(words).to_string();
        blocking(|| -> Result<(), String> {
            let conn = store()?.connect().map_err(managed::db_err)?;
            managed::ensure_tables(&conn)?;
            conn.execute(
                "INSERT INTO mcp_managed_servers
                    (id, name, transport, url, command, args_json, env_keys_json, header_keys_json,
                     auth_mode, engines_json, enabled, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11)",
                rusqlite::params![
                    id,
                    new.name,
                    transport,
                    url,
                    argv.first(),
                    list(argv.get(1..).unwrap_or_default()),
                    list(env),
                    list(headers),
                    if headers.is_empty() {
                        "none"
                    } else {
                        "headers"
                    },
                    json!([FOR_MISTY]).to_string(),
                    chrono::Utc::now().timestamp_millis(),
                ],
            )
            .map_err(managed::db_err)?;
            Ok(())
        })?;
        self.cache.changed("mcp");
        self.record_fact_public(
            config,
            RecordedFact {
                data: Some(json!({ "server": new.name })),
                ..fact(
                    "mcp_server",
                    format!("Added the MCP server {}", new.name),
                    true,
                )
            },
        );
        let mut answer = json!({ "added": new.name });
        if new.keys.is_empty() {
            return Ok(answer);
        }
        answer["needs"] = json!(new.keys);
        if super::person::is_person(config) {
            answer["next"] = json!("Enter its keys in Misty, in Hub › Extensions.");
            return Ok(answer);
        }
        let site: Vec<&str> = match &new.how {
            NewHow::Address(url) => url.host_str().into_iter().collect(),
            NewHow::Program(_) => Vec::new(),
        };
        for key in &new.keys {
            let card = json!({
                "secretName": vault_name(&id, key),
                "reason": format!("The MCP server {} needs its key {key}.", new.name),
                "allowedDomains": site,
            });
            blocking(|| self.exec_secrets_request(config, &card))?;
        }
        answer["next"] = json!(
            "The owner has a card for each key. Until they fill it in, the server can't be used."
        );
        Ok(answer)
    }

    /// A server that was added in Misty, which is the only kind changed here.
    fn misty_row(args: &Value) -> Result<ManagedServerRow, String> {
        let server = pick(all_servers()?, str_field(args, "server"))?;
        match server.kind {
            Kind::Misty(row) => Ok(row),
            Kind::Theirs(_) => Err(format!(
                "{} is set up in the files of {}, which Misty never writes in. The owner changes it there.",
                server.name, server.place
            )),
        }
    }

    fn mcp_changed(&self, row: &ManagedServerRow) {
        self.cache.changed("mcp");
        let id = format!("managed:{} ", row.id);
        self.lines.close(|_, server| server.starts_with(&id));
    }

    async fn mcp_remove(&self, config: &HostMcpRun, args: &Value) -> Result<Value, String> {
        let row = blocking(|| -> Result<ManagedServerRow, String> {
            let row = Self::misty_row(args)?;
            let sealed = managed::load_sealed_secrets(&row.id)?;
            if sealed.bearer_token.is_some() || !sealed.headers.is_empty() || !sealed.env.is_empty()
            {
                return Err(format!(
                    "The app keeps keys for {}, so the owner removes it there, in Hub › Extensions.",
                    row.name
                ));
            }
            let conn = store()?.connect().map_err(managed::db_err)?;
            conn.execute("DELETE FROM mcp_managed_servers WHERE id = ?1", [&row.id])
                .map_err(managed::db_err)?;
            conn.execute(
                "DELETE FROM mcp_disabled_tools WHERE server_key = ?1",
                [format!("managed:{}", row.id)],
            )
            .map_err(managed::db_err)?;
            Ok(row)
        })?;
        self.mcp_changed(&row);
        for key in row.env_keys.iter().chain(&row.header_keys) {
            let name = vault_name(&row.id, key);
            // The page with the owner's keys lists it too, so it goes the way a key deleted there does.
            let ask = json!({ "do": "secret.delete", "name": name }).to_string();
            let gone = match self.control_opt() {
                Some(control) => control.handle_workflows(&ask).await.is_ok(),
                None => false,
            };
            if !gone {
                let _ = misty_core::storage::keychain::delete(VAULT, &format!("secret:{name}"));
            }
        }
        self.record_fact_public(
            config,
            fact(
                "mcp_server",
                format!("Removed the MCP server {}", row.name),
                true,
            ),
        );
        Ok(json!({ "removed": row.name }))
    }

    fn mcp_set_enabled(&self, config: &HostMcpRun, args: &Value) -> Result<Value, String> {
        let on = args["enabled"] == true;
        let row = blocking(|| -> Result<ManagedServerRow, String> {
            let row = Self::misty_row(args)?;
            let conn = store()?.connect().map_err(managed::db_err)?;
            conn.execute(
                "UPDATE mcp_managed_servers SET enabled = ?2, updated_at = ?3 WHERE id = ?1",
                rusqlite::params![row.id, i64::from(on), chrono::Utc::now().timestamp_millis()],
            )
            .map_err(managed::db_err)?;
            Ok(row)
        })?;
        self.mcp_changed(&row);
        let word = if on { "on" } else { "off" };
        self.record_fact_public(
            config,
            fact(
                "mcp_server",
                format!("Turned the MCP server {} {word}", row.name),
                true,
            ),
        );
        Ok(json!({ "server": row.name, "enabled": on }))
    }
}

#[cfg(test)]
#[path = "mcp_servers_tests.rs"]
mod tests;
