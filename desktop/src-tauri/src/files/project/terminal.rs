// The terminal panel: the person's own shells in a linked folder, one real pseudo-terminal per
// tab, kept by Misty's agents host (`host::terminals`) so a shell outlives Misty's window and
// Misty itself.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use misty_core::protocol::hub::Notice;
use misty_core::protocol::{ClientMessage, HostError, HostEvent, Reply};
use serde::Serialize;
use serde_json::json;
use tauri::{Emitter, Manager};

use crate::app::runtime::MistyRuntime;

use super::{linked_path, person_window};
use access::{check_private_owner, owned, require_project};

mod access;
mod adopt;
pub mod status;
pub mod workspace_agent;
pub mod workspace_storage;

pub(crate) use adopt::record_adoptable;

const FLUSH_INTERVAL: Duration = Duration::from_millis(32);
const FLUSH_BYTES: usize = 64 * 1024;
const MOST_PER_WRITE: usize = 512 * 1024;
const OUTPUT: &str = "misty://terminal-output";
const CLOSED: &str = "misty://terminal-closed";
const STATE: &str = "misty://terminal-state";
const GONE: &str = "That terminal has closed.";
const ELSEWHERE: &str = "That terminal belongs to another window.";
const MODE_PREFIX: &str = "mode-terminal-";

fn scoped(id: &str) -> bool {
    id.starts_with(MODE_PREFIX)
}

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
    account: String,
    folder: PathBuf,
    mode: Option<ModeOwner>,
    expected: u64,
    text: Utf8Stream,
    catching_up: bool,
}

// Mirror navigationKey's [account, profile, window id, Space] tuple. The renderer's
// navigation key distinguishes tabs; native window, account and folder checks still apply.
#[derive(Clone, serde::Deserialize, PartialEq, Eq)]
struct ModeOwner(String, String, String, Option<String>);

impl ModeOwner {
    fn matches(&self, window: &str) -> bool {
        let Self(account, profile, window_id, space) = self;
        // The renderer can mount during a profile transition. A missing window
        // account cannot prove ownership of an existing terminal or its replay.
        if account.is_empty()
            || profile.is_empty()
            || window_id.is_empty()
            || crate::agents::run_control::windows::account_of_window(window).as_ref()
                != Some(account)
        {
            return false;
        }
        crate::browser::app_windows::window_state(window).is_some_and(|state| {
            let current = state
                .space
                .as_deref()
                .filter(|key| !matches!(*key, "none" | "personal"));
            let space_ok = space.as_deref() == Some("global") || current == space.as_deref();
            state.profile == *profile && state.window_id == *window_id && space_ok
        })
    }

    async fn checked(window: &str, scope: &str) -> Result<Self, String> {
        let owner: Self = serde_json::from_str(scope).map_err(|_| ELSEWHERE)?;
        // The window switch and the first render travel over separate IPC calls.
        for _ in 0..10 {
            if owner.matches(window) {
                return Ok(owner);
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        Err(ELSEWHERE.into())
    }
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
        misty_agents::engine::run_env::windows_shell()
            .to_string_lossy()
            .into_owned()
    }
    #[cfg(not(windows))]
    {
        std::env::var("SHELL").unwrap_or_else(|_| {
            let shell = if cfg!(target_os = "macos") {
                "/bin/zsh"
            } else {
                "/bin/bash"
            };
            shell.into()
        })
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
    events: Vec<(Option<ModeOwner>, String)>,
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
    fn push(&mut self, owner: Option<ModeOwner>, event: String) -> Next {
        self.bytes += event.len();
        self.events.push((owner, event));
        if self.bytes >= FLUSH_BYTES {
            Next::Flush
        } else if self.scheduled {
            Next::Wait
        } else {
            self.scheduled = true;
            Next::Schedule
        }
    }

    fn take(&mut self, window: &str) -> Option<String> {
        self.scheduled = false;
        if self.events.is_empty() {
            return None;
        }
        self.bytes = 0;
        // A Space or account may have changed since these bytes were queued.
        let events: Vec<_> = std::mem::take(&mut self.events)
            .into_iter()
            .filter_map(|(owner, event)| owner.is_none_or(|o| o.matches(window)).then_some(event))
            .collect();
        (!events.is_empty()).then(|| format!("[{}]", events.join(",")))
    }
}

static BATCHES: LazyLock<Mutex<HashMap<String, Pending>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn flush(window: &str) {
    let payload = lock(&BATCHES)
        .get_mut(window)
        .and_then(|pending| pending.take(window));
    if let Some(payload) = payload {
        emit(window, OUTPUT, payload);
    }
}

fn send(window: &str, id: &str, data: String, reset: bool) {
    if data.is_empty() && !reset {
        return;
    }
    let owner = if scoped(id) {
        let Some(owner) = tracked().get(id).and_then(|t| t.mode.clone()) else {
            return;
        };
        Some(owner)
    } else {
        None
    };
    // Flush short escape chunks immediately so interactive terminal queries
    // (CSI 14t/16t/18t, DA1, XTSMGRAPHICS, DSR) don't stall on the 32ms batch timer.
    let immediate = reset || (data.len() <= 256 && data.contains('\x1b'));
    let event = if reset {
        json!({ "id": id, "data": data, "reset": true }).to_string()
    } else {
        json!({ "id": id, "data": data }).to_string()
    };
    let next = lock(&BATCHES)
        .entry(window.to_string())
        .or_default()
        .push(owner, event);
    match if immediate { Next::Flush } else { next } {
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
        if !tracked().contains_key(&id) {
            return;
        }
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
            custom_label,
            ..
        }) => {
            let window = tracked()
                .get(id.as_str())
                .filter(|terminal| {
                    terminal
                        .mode
                        .as_ref()
                        .is_none_or(|o| o.matches(&terminal.window))
                })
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
                        "customLabel": custom_label,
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

fn agent_state(state: misty_core::protocol::AgentState) -> &'static str {
    match state {
        misty_core::protocol::AgentState::Idle => "idle",
        misty_core::protocol::AgentState::Working => "working",
        misty_core::protocol::AgentState::Blocked => "blocked",
        misty_core::protocol::AgentState::Unknown => "unknown",
    }
}

fn lent_folders(
    db: &misty_core::storage::store::Store,
    account: &str,
    folder: &Path,
) -> Vec<(PathBuf, bool)> {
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
            let root = misty_core::files::fs::canonicalize(&grant.root).ok()?;
            misty_core::files::fs::is_dir(&root).then_some((root, grant.caps.writes()))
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
    pixel_width: Option<u16>,
    pixel_height: Option<u16>,
    replay: Option<bool>,
    attach_only: Option<bool>,
    mode_scope: Option<String>,
) -> Result<(), String> {
    person_window(&webview)?;
    if id.is_empty() || id.len() > 128 {
        return Err("That isn't a terminal.".into());
    }
    let scratch = folder.is_empty();
    let private = misty_core::protocol::private_terminal_id(&id);
    access::check_open(&id, scratch, attach_only, replay)?;
    let folder = if scratch {
        PathBuf::new()
    } else {
        linked_path(&app, &account, &folder).await?
    };
    if !scratch && !misty_core::files::fs::is_dir(&folder) {
        return Err("That folder is gone.".into());
    }
    remember_app(&app);
    let window = webview.label().to_string();
    let mode = match (scoped(&id), mode_scope) {
        (true, Some(scope)) => {
            let owner = ModeOwner::checked(&window, &scope).await?;
            if owner.0 != account {
                return Err(ELSEWHERE.into());
            }
            if misty_core::protocol::valid_agent_terminal_id(&id) {
                workspace_agent::verify_folder(&webview, &owner, &folder).await?;
            } else if private {
                require_project(&webview, &owner, &folder).await?;
            }
            Some(owner)
        }
        (false, None) => None,
        _ => return Err(ELSEWHERE.into()),
    };
    let mut needs_adopt = false;
    {
        let held = tracked();
        if let Some(terminal) = held.get(&id) {
            if terminal.window != window
                || terminal.account != account
                || terminal.folder != folder
                || terminal.mode != mode
                || (mode.is_some() && attach_only != Some(true))
            {
                return Err(ELSEWHERE.into());
            }
            if replay != Some(true) && attach_only != Some(true) {
                return Ok(());
            }
        } else if attach_only == Some(true) {
            needs_adopt = true;
        }
    }
    if needs_adopt && !adopt::take_and_track(&id, &window, &account, &folder, &mode) {
        return Err(GONE.into());
    }
    // Restoring a view may replay a live shell but must never recreate a closed one.
    if attach_only == Some(true) {
        let hub = crate::host::current()?;
        let attached = hub
            .request(ClientMessage::TerminalAttach {
                id: id.clone(),
                since_seq: None,
            })
            .await;
        if private && matches!(attached, Err(HostError::NotFound(_))) {
            ended(&id);
            return Err(GONE.into());
        }
        return attached.map(|_| ()).map_err(host_error);
    }
    let hub = crate::host::current()?;
    let request = if private {
        let owner = mode.as_ref().ok_or(ELSEWHERE)?;
        ClientMessage::TerminalScratchOpen {
            id: id.clone(),
            owner: misty_core::protocol::ScratchOwner {
                account: owner.0.clone(),
                profile: owner.1.clone(),
                window_id: owner.2.clone(),
                space: owner.3.clone(),
            },
            window: window.clone(),
            env: terminal_env(),
            cols: cols.clamp(2, 500),
            rows: rows.clamp(2, 250),
            pixel_width: pixel_width.unwrap_or(0),
            pixel_height: pixel_height.unwrap_or(0),
        }
    } else {
        let lent = {
            let db = app.state::<MistyRuntime>().environment.store();
            let folder = folder.clone();
            let account = account.clone();
            tokio::task::spawn_blocking(move || lent_folders(&db, &account, &folder))
                .await
                .map_err(|error| error.to_string())?
        };
        ClientMessage::TerminalOpen {
            id: id.clone(),
            account: account.clone(),
            window: window.clone(),
            folder: folder.clone(),
            lent,
            engine_folders: engine_folders(),
            env: terminal_env(),
            cols,
            rows,
            pixel_width: pixel_width.unwrap_or(0),
            pixel_height: pixel_height.unwrap_or(0),
        }
    };
    let opened = hub.request(request).await.map_err(host_error)?;
    let Reply::Terminal(info) = opened else {
        return Err("Misty's agents host didn't open the terminal.".into());
    };
    // A new mode tab must never adopt an existing detached host session by id.
    if mode.is_some() && !info.created {
        return Err(ELSEWHERE.into());
    }
    if private && (!info.running || info.id != id || info.folder != folder || info.window != window)
    {
        return Err(GONE.into());
    }
    tracked().insert(
        id.clone(),
        Tracked {
            window,
            account,
            folder,
            mode,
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
    check_private_owner(&webview, &id).await?;
    let hub = crate::host::current()?;
    for (part, piece) in data.as_bytes().chunks(MOST_PER_WRITE).enumerate() {
        // A Space change or project unlink can land while the previous
        // part of a large paste awaits its host acknowledgement.
        if part > 0 && scoped(&id) {
            if !owned(&webview, &id)? {
                return Err(GONE.into());
            }
            check_private_owner(&webview, &id).await?;
        }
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
    pixel_width: Option<u16>,
    pixel_height: Option<u16>,
) -> Result<(), String> {
    person_window(&webview)?;
    if !owned(&webview, &id)? {
        return Ok(());
    }
    check_private_owner(&webview, &id).await?;
    let hub = crate::host::current()?;
    match hub
        .request(ClientMessage::TerminalResize {
            id,
            cols,
            rows,
            pixel_width: pixel_width.unwrap_or(0),
            pixel_height: pixel_height.unwrap_or(0),
        })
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
    if !owned(&webview, &id)? && scoped(&id) {
        return Err(GONE.into());
    }
    let hub = crate::host::current()?;
    hub.request(ClientMessage::TerminalClose { id: id.clone() })
        .await
        .map_err(host_error)?;
    tracked().remove(&id);
    Ok(())
}

fn pane_label(name: &str) -> Result<Option<String>, String> {
    if name.chars().any(char::is_control) || name.chars().count() > 80 {
        return Err("Use a single line of at most 80 characters.".into());
    }
    let label = name.trim();
    Ok((!label.is_empty()).then(|| label.to_owned()))
}

fn mode_folder(window: &str, id: &str, owner: &ModeOwner) -> Result<PathBuf, String> {
    if !scoped(id) || !owner.matches(window) {
        return Err(ELSEWHERE.into());
    }
    tracked()
        .get(id)
        .filter(|t| t.window == window && t.mode.as_ref() == Some(owner))
        .map(|t| t.folder.clone())
        .ok_or_else(|| ELSEWHERE.to_string())
}

#[tauri::command]
pub async fn project_terminal_scrollback<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    mode_scope: String,
    id: String,
) -> Result<String, String> {
    person_window(&webview)?;
    let window = webview.label();
    let owner = ModeOwner::checked(window, &mode_scope).await?;
    let folder = mode_folder(window, &id, &owner)?;
    check_private_owner(&webview, &id).await?;
    let path = folder.to_string_lossy();
    if !path.is_empty() && linked_path(&app, &owner.0, &path).await? != folder {
        return Err(ELSEWHERE.into());
    }
    let reply = crate::host::current()?
        .request(ClientMessage::TerminalRead {
            id: id.clone(),
            lines: 5000,
        })
        .await
        .map_err(host_error)?;
    let Reply::TerminalText { id: returned, text } = reply else {
        return Err("Couldn't read this terminal.".into());
    };
    if id != returned
        || (!path.is_empty() && linked_path(&app, &owner.0, &path).await? != folder)
        || mode_folder(window, &id, &owner)? != folder
    {
        return Err(ELSEWHERE.into());
    }
    Ok(text)
}

/// What runs in a terminal at this moment, and whether it hides what is typed, before an agent writes in it.
#[tauri::command]
pub async fn project_terminal_now<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    mode_scope: String,
    id: String,
) -> Result<serde_json::Value, String> {
    person_window(&webview)?;
    let owner = ModeOwner::checked(webview.label(), &mode_scope).await?;
    mode_folder(webview.label(), &id, &owner)?;
    check_private_owner(&webview, &id).await?;
    let reply = crate::host::current()?
        .request(ClientMessage::TerminalNow { id })
        .await
        .map_err(host_error)?;
    let Reply::Json(now) = reply else {
        return Err("Couldn't read this terminal.".into());
    };
    serde_json::from_str(&now).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn project_terminal_label<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    mode_scope: String,
    id: String,
    name: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let owner = ModeOwner::checked(webview.label(), &mode_scope).await?;
    mode_folder(webview.label(), &id, &owner)?;
    check_private_owner(&webview, &id).await?;
    let label = pane_label(&name)?;
    crate::host::current()?
        .request(ClientMessage::TerminalSetLabel { id, label })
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
    mode_scope: Option<String>,
) -> Result<Vec<KeptTerminal>, String> {
    person_window(&webview)?;
    if let Some(scope) = mode_scope {
        // A renderer reload can recover existing tabs in its own window. Do not
        // enumerate the host's global list or infer ownership from a folder path.
        let owner = ModeOwner::checked(webview.label(), &scope).await?;
        let mut kept: Vec<KeptTerminal> = tracked()
            .iter()
            .filter_map(|(id, terminal)| {
                (terminal.window == webview.label() && terminal.mode.as_ref() == Some(&owner)).then(
                    || KeptTerminal {
                        id: id.clone(),
                        folder: terminal.folder.to_string_lossy().into_owned(),
                        title: None,
                        running: true,
                        shown: true,
                    },
                )
            })
            .collect();
        adopt::claim_global_list(&webview, &owner, &mut kept).await;
        let mut visible = Vec::new();
        for terminal in kept {
            if check_private_owner(&webview, &terminal.id).await.is_ok() {
                visible.push(terminal);
            }
        }
        if !owner.matches(webview.label()) {
            return Err(ELSEWHERE.into());
        }
        return Ok(visible);
    }
    let current_account = crate::agents::run_control::windows::account_of_window(webview.label());
    let listed = crate::host::current()?
        .request(ClientMessage::TerminalList)
        .await
        .map_err(host_error)?;
    let Reply::Terminals(terminals) = listed else {
        return Err("Misty's agents host didn't list its terminals.".into());
    };
    Ok(adopt::filter_unscoped_for_account(
        terminals,
        current_account.as_deref(),
    ))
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
            // Window-bound terminal clients have no other viewers or shared list.
            // Retire the client on window close. Its local server keeps the panes.
            let request = if misty_core::protocol::private_terminal_id(&id) {
                ClientMessage::TerminalClose { id }
            } else {
                ClientMessage::TerminalDetach { id }
            };
            let _ = hub.request(request).await;
        }
    });
}

pub fn leave_all() {
    tracked().clear();
    adopt::clear();
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "terminal_tests.rs"]
mod session_tests;
