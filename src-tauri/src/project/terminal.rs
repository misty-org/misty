// The terminal panel: the person's own shells in a linked folder, one real pseudo-terminal per tab, kept
// by Misty's agents host (`host::terminals`) so a shell outlives Misty's window and Misty itself.
// This side checks the window and the folder, sends the folders lent to the chat's agent, and passes
// each shell's output to the window showing it, batched as desktop-cc-gui did.
//
// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong): terminal.rs and the
// output batching of event_sink.rs. See NOTICE.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use protocol::hub::Notice;
use protocol::{ClientMessage, HostError, HostEvent, Reply};
use serde::Serialize;
use serde_json::json;
use tauri::{Emitter, Manager};

use crate::app::runtime::MistyRuntime;

use super::{linked_path, person_window};

const FLUSH_INTERVAL: Duration = Duration::from_millis(32);
const FLUSH_BYTES: usize = 64 * 1024;
const MOST_PER_WRITE: usize = 512 * 1024;
const OUTPUT: &str = "misty://terminal-output";
const CLOSED: &str = "misty://terminal-closed";
const STATE: &str = "misty://terminal-state";
const GONE: &str = "That terminal has closed.";
const ELSEWHERE: &str = "That terminal belongs to another window.";

type Emit = Box<dyn Fn(&str, &str, Box<serde_json::value::RawValue>) + Send + Sync>;

static EMIT: OnceLock<Emit> = OnceLock::new();

fn remember_app<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let app = app.clone();
    let _ = EMIT.set(Box::new(move |window, event, payload| {
        let _ = app.emit_to(window, event, payload);
    }));
}

fn emit(window: &str, event: &str, payload: String) {
    let (Some(emit), Ok(raw)) = (
        EMIT.get(),
        serde_json::value::RawValue::from_string(payload),
    ) else {
        return;
    };
    emit(window, event, raw);
}

struct Tracked {
    window: String,
    expected: u64,
    text: Utf8Stream,
    catching_up: bool,
}

static TRACKED: LazyLock<Mutex<HashMap<String, Tracked>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn tracked() -> MutexGuard<'static, HashMap<String, Tracked>> {
    lock(&TRACKED)
}

fn shell() -> String {
    #[cfg(windows)]
    {
        std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into())
    }
    #[cfg(not(windows))]
    {
        std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into())
    }
}

fn locale() -> String {
    let found = std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LANG"))
        .unwrap_or_default();
    utf8_locale(&found)
}

fn utf8_locale(found: &str) -> String {
    let lower = found.to_lowercase();
    if lower.contains("utf-8") || lower.contains("utf8") {
        found.to_string()
    } else {
        "en_US.UTF-8".to_string()
    }
}

#[derive(Default)]
struct Utf8Stream {
    held: Vec<u8>,
}

impl Utf8Stream {
    fn feed(&mut self, bytes: &[u8]) -> String {
        self.held.extend_from_slice(bytes);
        let mut text = String::new();
        loop {
            match std::str::from_utf8(&self.held) {
                Ok(whole) => {
                    text.push_str(whole);
                    self.held.clear();
                    return text;
                }
                Err(error) => {
                    let good = error.valid_up_to();
                    text.push_str(&String::from_utf8_lossy(&self.held[..good]));
                    self.held.drain(..good);
                    match error.error_len() {
                        None => return text,
                        Some(bad) => {
                            self.held.drain(..bad.min(self.held.len()));
                        }
                    }
                }
            }
        }
    }
}

#[derive(Default)]
struct Pending {
    events: Vec<String>,
    bytes: usize,
    scheduled: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Next {
    Flush,
    Schedule,
    Wait,
}

impl Pending {
    fn push(&mut self, event: String) -> Next {
        self.bytes += event.len();
        self.events.push(event);
        if self.bytes >= FLUSH_BYTES {
            Next::Flush
        } else if self.scheduled {
            Next::Wait
        } else {
            self.scheduled = true;
            Next::Schedule
        }
    }

    fn take(&mut self) -> Option<String> {
        self.scheduled = false;
        if self.events.is_empty() {
            return None;
        }
        self.bytes = 0;
        Some(format!("[{}]", std::mem::take(&mut self.events).join(",")))
    }
}

static BATCHES: LazyLock<Mutex<HashMap<String, Pending>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn flush(window: &str) {
    let payload = lock(&BATCHES).get_mut(window).and_then(Pending::take);
    if let Some(payload) = payload {
        emit(window, OUTPUT, payload);
    }
}

fn send(window: &str, id: &str, data: String, reset: bool) {
    if data.is_empty() && !reset {
        return;
    }
    let event = if reset {
        json!({ "id": id, "data": data, "reset": true }).to_string()
    } else {
        json!({ "id": id, "data": data }).to_string()
    };
    let next = lock(&BATCHES)
        .entry(window.to_string())
        .or_default()
        .push(event);
    match next {
        Next::Flush => flush(window),
        Next::Schedule => {
            let window = window.to_string();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(FLUSH_INTERVAL).await;
                flush(&window);
            });
        }
        Next::Wait => {}
    }
}

enum Delivered {
    Shown(String, String),
    Behind(u64),
    Nothing,
}

fn deliver(held: &mut HashMap<String, Tracked>, id: &str, seq: u64, bytes: &[u8]) -> Delivered {
    let Some(terminal) = held.get_mut(id) else {
        return Delivered::Nothing;
    };
    let end = seq + bytes.len() as u64;
    if end <= terminal.expected {
        return Delivered::Nothing;
    }
    if seq > terminal.expected {
        if terminal.catching_up {
            return Delivered::Nothing;
        }
        terminal.catching_up = true;
        return Delivered::Behind(terminal.expected);
    }
    let fresh = &bytes[(terminal.expected - seq) as usize..];
    terminal.expected = end;
    Delivered::Shown(terminal.window.clone(), terminal.text.feed(fresh))
}

fn catch_up(id: String, since: Option<u64>) {
    tauri::async_runtime::spawn(async move {
        let Ok(hub) = crate::host::current() else {
            return;
        };
        let attached = hub
            .request(ClientMessage::TerminalAttach {
                id: id.clone(),
                since_seq: since,
            })
            .await;
        match attached {
            Err(HostError::NotFound(_)) => ended(&id),
            _ => {
                if let Some(terminal) = tracked().get_mut(&id) {
                    terminal.catching_up = false;
                }
            }
        }
    });
}

fn ended(id: &str) {
    let window = tracked().remove(id).map(|terminal| terminal.window);
    if let Some(window) = window {
        flush(&window);
        emit(&window, CLOSED, json!({ "id": id }).to_string());
    }
}

fn left(held: &mut HashMap<String, Tracked>) -> Vec<(String, String)> {
    held.drain()
        .map(|(id, terminal)| (id, terminal.window))
        .collect()
}

pub(crate) fn host_gone() {
    let gone = left(&mut tracked());
    for (id, window) in gone {
        flush(&window);
        emit(&window, CLOSED, json!({ "id": id }).to_string());
    }
}

pub(crate) fn host_notice(notice: &Notice<'_>) {
    match notice {
        Notice::Event(HostEvent::TerminalOutput { id, seq, bytes }) => {
            let delivered = deliver(&mut tracked(), id, *seq, bytes);
            match delivered {
                Delivered::Shown(window, text) => send(&window, id, text, false),
                Delivered::Behind(since) => catch_up(id.clone(), Some(since)),
                Delivered::Nothing => {}
            }
        }
        Notice::Event(HostEvent::TerminalSnapshot { id, seq, ansi }) => {
            let shown = tracked().get_mut(id.as_str()).map(|terminal| {
                terminal.expected = *seq;
                terminal.catching_up = false;
                terminal.text = Utf8Stream::default();
                (terminal.window.clone(), terminal.text.feed(ansi))
            });
            if let Some((window, text)) = shown {
                send(&window, id, text, true);
            }
        }
        Notice::Event(HostEvent::TerminalClosed { id, .. }) => ended(id),
        Notice::Event(HostEvent::TerminalState {
            id,
            agent,
            state,
            title,
            ..
        }) => {
            let window = tracked()
                .get(id.as_str())
                .map(|terminal| terminal.window.clone());
            if let Some(window) = window {
                emit(
                    &window,
                    STATE,
                    json!({
                        "id": id,
                        "agent": agent,
                        "state": agent_state(*state),
                        "title": title,
                    })
                    .to_string(),
                );
            }
        }
        Notice::Connected { again: true } | Notice::Lagged => {
            let behind: Vec<(String, u64)> = tracked()
                .iter_mut()
                .map(|(id, terminal)| {
                    terminal.catching_up = true;
                    (id.clone(), terminal.expected)
                })
                .collect();
            for (id, since) in behind {
                catch_up(id, Some(since));
            }
        }
        _ => {}
    }
}

fn agent_state(state: protocol::AgentState) -> &'static str {
    match state {
        protocol::AgentState::Idle => "idle",
        protocol::AgentState::Working => "working",
        protocol::AgentState::Blocked => "blocked",
        protocol::AgentState::Unknown => "unknown",
    }
}

fn owned<R: tauri::Runtime>(webview: &tauri::Webview<R>, id: &str) -> Result<bool, String> {
    match tracked().get(id) {
        None => Ok(false),
        Some(terminal) if terminal.window == webview.label() => Ok(true),
        Some(_) => Err(ELSEWHERE.into()),
    }
}

fn lent_folders(db: &storage::store::Store, account: &str, folder: &Path) -> Vec<(PathBuf, bool)> {
    let Some(chat) = crate::engines::chat_folder::chat_of_folder(db, folder) else {
        return Vec::new();
    };
    let agent = crate::agents::lent_changes::agent_of_chat(db, account, &chat);
    if agent.is_empty() {
        return Vec::new();
    }
    crate::agents::file_grants::live_in(db, &agent)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|grant| {
            let root = ::files::fs::canonicalize(&grant.root).ok()?;
            ::files::fs::is_dir(&root).then_some((root, grant.caps.writes()))
        })
        .collect()
}

fn engine_folders() -> Vec<PathBuf> {
    use crate::engines::{codex_home, engine_home};
    vec![
        engine_home(Some("CLAUDE_CONFIG_DIR"), ".claude"),
        codex_home(),
        engine_home(Some("GROK_HOME"), ".grok"),
        engine_home(Some("ANTIGRAVITY_HOME"), ".gemini/antigravity-cli"),
    ]
}

fn terminal_env() -> Vec<(String, String)> {
    let mut env = vec![
        (
            "PATH".to_owned(),
            crate::engines::resolve::search_path()
                .to_string_lossy()
                .into_owned(),
        ),
        ("LANG".to_owned(), locale()),
        ("SHELL".to_owned(), shell()),
    ];
    for name in ["USER", "LOGNAME"] {
        if let Ok(value) = std::env::var(name) {
            env.push((name.to_owned(), value));
        }
    }
    env
}

fn host_error(error: HostError) -> String {
    match error {
        HostError::NotFound(why) | HostError::Denied(why) | HostError::Failed(why) => why,
        other => crate::host::failed(other),
    }
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn project_terminal_open<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    account: String,
    id: String,
    folder: String,
    cols: u16,
    rows: u16,
    replay: Option<bool>,
) -> Result<(), String> {
    person_window(&webview)?;
    if id.is_empty() || id.len() > 128 {
        return Err("That isn't a terminal.".into());
    }
    let folder = linked_path(&app, &account, &folder).await?;
    if !::files::fs::is_dir(&folder) {
        return Err("That folder is gone.".into());
    }
    remember_app(&app);
    let window = webview.label().to_string();
    if tracked()
        .get(&id)
        .is_some_and(|terminal| terminal.window == window)
        && replay != Some(true)
    {
        return Ok(());
    }
    let lent = {
        let db = app.state::<MistyRuntime>().environment.store();
        let folder = folder.clone();
        let account = account.clone();
        tokio::task::spawn_blocking(move || lent_folders(&db, &account, &folder))
            .await
            .map_err(|error| error.to_string())?
    };
    let hub = crate::host::current()?;
    let opened = hub
        .request(ClientMessage::TerminalOpen {
            id: id.clone(),
            account,
            window: window.clone(),
            folder,
            lent,
            engine_folders: engine_folders(),
            env: terminal_env(),
            cols,
            rows,
        })
        .await
        .map_err(host_error)?;
    let Reply::Terminal(info) = opened else {
        return Err("Misty's agents host didn't open the terminal.".into());
    };
    tracked().insert(
        id.clone(),
        Tracked {
            window,
            expected: if info.created { 0 } else { info.seq },
            text: Utf8Stream::default(),
            catching_up: !info.created,
        },
    );
    if !info.created {
        hub.request(ClientMessage::TerminalAttach {
            id: id.clone(),
            since_seq: None,
        })
        .await
        .map_err(host_error)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn project_terminal_write<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    id: String,
    data: String,
) -> Result<(), String> {
    person_window(&webview)?;
    if !owned(&webview, &id)? {
        return Err(GONE.into());
    }
    let hub = crate::host::current()?;
    for piece in data.as_bytes().chunks(MOST_PER_WRITE) {
        match hub
            .request(ClientMessage::TerminalWrite {
                id: id.clone(),
                bytes: piece.to_vec(),
            })
            .await
        {
            Ok(_) => {}
            Err(HostError::NotFound(_)) => {
                tracked().remove(&id);
                return Err(GONE.into());
            }
            Err(other) => return Err(host_error(other)),
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn project_terminal_resize<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    person_window(&webview)?;
    if !owned(&webview, &id)? {
        return Ok(());
    }
    let hub = crate::host::current()?;
    match hub
        .request(ClientMessage::TerminalResize { id, cols, rows })
        .await
    {
        Ok(_) | Err(HostError::NotFound(_)) => Ok(()),
        Err(other) => Err(host_error(other)),
    }
}

#[tauri::command]
pub async fn project_terminal_close<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    id: String,
) -> Result<(), String> {
    person_window(&webview)?;
    if id.is_empty() || id.len() > 128 {
        return Err("That isn't a terminal.".into());
    }
    owned(&webview, &id)?;
    tracked().remove(&id);
    let hub = crate::host::current()?;
    hub.request(ClientMessage::TerminalClose { id })
        .await
        .map(|_| ())
        .map_err(host_error)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptTerminal {
    id: String,
    folder: String,
    title: Option<String>,
    running: bool,
    shown: bool,
}

#[tauri::command]
pub async fn project_terminal_list<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
) -> Result<Vec<KeptTerminal>, String> {
    person_window(&webview)?;
    let listed = crate::host::current()?
        .request(ClientMessage::TerminalList)
        .await
        .map_err(host_error)?;
    let Reply::Terminals(terminals) = listed else {
        return Err("Misty's agents host didn't list its terminals.".into());
    };
    let held = tracked();
    Ok(terminals
        .into_iter()
        .map(|terminal| KeptTerminal {
            shown: held.contains_key(&terminal.id),
            id: terminal.id,
            folder: terminal.folder.to_string_lossy().into_owned(),
            title: terminal.title,
            running: terminal.running,
        })
        .collect())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostInfo {
    platform: &'static str,
    shell_path: String,
}

#[tauri::command]
pub fn project_terminal_host_info<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
) -> Result<HostInfo, String> {
    person_window(&webview)?;
    Ok(HostInfo {
        platform: std::env::consts::OS,
        shell_path: shell(),
    })
}

pub fn close_window(window: &str) {
    let left: Vec<String> = {
        let mut held = tracked();
        let ids: Vec<String> = held
            .iter()
            .filter(|(_, terminal)| terminal.window == window)
            .map(|(id, _)| id.clone())
            .collect();
        for id in &ids {
            held.remove(id);
        }
        ids
    };
    lock(&BATCHES).remove(window);
    if left.is_empty() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let Ok(hub) = crate::host::current() else {
            return;
        };
        for id in left {
            let _ = hub.request(ClientMessage::TerminalDetach { id }).await;
        }
    });
}

pub fn leave_all() {
    tracked().clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_split_across_reads_is_kept_whole() {
        let mut stream = Utf8Stream::default();
        let text = "héllo 中文";
        let bytes = text.as_bytes();
        let cut = text.find('中').unwrap() + 1;
        let first = stream.feed(&bytes[..cut]);
        let second = stream.feed(&bytes[cut..]);
        assert_eq!(first, "héllo ");
        assert_eq!(format!("{first}{second}"), text);
    }

    #[test]
    fn bytes_that_are_not_text_are_dropped_and_reading_goes_on() {
        let mut stream = Utf8Stream::default();
        assert_eq!(stream.feed(b"ok\xff\xfeend"), "okend");
        assert_eq!(stream.feed(b"\xe4"), "");
        assert_eq!(stream.feed("\u{4e2d}".as_bytes()[1..].as_ref()), "中");
    }

    #[test]
    fn output_waits_for_the_interval_unless_it_is_large() {
        let mut pending = Pending::default();
        assert_eq!(pending.push("\"a\"".into()), Next::Schedule);
        assert_eq!(pending.push("\"b\"".into()), Next::Wait);
        assert_eq!(pending.take().as_deref(), Some("[\"a\",\"b\"]"));
        assert_eq!(pending.take(), None);
        assert_eq!(pending.push("\"c\"".into()), Next::Schedule);
        let big = format!("\"{}\"", "x".repeat(FLUSH_BYTES));
        assert_eq!(pending.push(big), Next::Flush);
        assert!(pending.take().unwrap().starts_with("[\"c\","));
        assert_eq!(pending.bytes, 0);
    }

    #[test]
    fn the_locale_is_always_utf8() {
        assert_eq!(utf8_locale("de_DE.UTF-8"), "de_DE.UTF-8");
        assert_eq!(utf8_locale("C"), "en_US.UTF-8");
        assert_eq!(utf8_locale(""), "en_US.UTF-8");
    }

    fn tracking(expected: u64) -> HashMap<String, Tracked> {
        HashMap::from([(
            "t".to_owned(),
            Tracked {
                window: "window-1".into(),
                expected,
                text: Utf8Stream::default(),
                catching_up: false,
            },
        )])
    }

    #[test]
    fn a_host_that_is_gone_closes_every_terminal_it_kept() {
        let mut held = tracking(4);
        assert_eq!(
            left(&mut held),
            vec![("t".to_owned(), "window-1".to_owned())]
        );
        assert!(held.is_empty());
        assert!(matches!(
            deliver(&mut held, "t", 4, b"late"),
            Delivered::Nothing
        ));
    }

    #[test]
    fn output_already_shown_is_skipped_and_a_gap_asks_to_catch_up_once() {
        let mut held = tracking(0);
        assert!(matches!(
            deliver(&mut held, "t", 0, b"hello"),
            Delivered::Shown(window, text) if window == "window-1" && text == "hello"
        ));
        assert!(matches!(
            deliver(&mut held, "t", 3, b"lo world"),
            Delivered::Shown(_, text) if text == " world"
        ));
        assert!(matches!(
            deliver(&mut held, "t", 0, b"hel"),
            Delivered::Nothing
        ));
        assert!(matches!(
            deliver(&mut held, "t", 20, b"x"),
            Delivered::Behind(11)
        ));
        assert!(matches!(
            deliver(&mut held, "t", 21, b"y"),
            Delivered::Nothing
        ));
        assert!(matches!(
            deliver(&mut held, "other", 0, b"z"),
            Delivered::Nothing
        ));
    }
}

#[cfg(test)]
#[path = "terminal_tests.rs"]
mod session_tests;
