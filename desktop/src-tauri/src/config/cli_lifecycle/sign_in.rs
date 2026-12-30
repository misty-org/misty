// Signing in to an engine's CLI from Settings: the vendor's own login runs in a hidden
// pseudo-terminal, which the dialog folds under Show details. The CLI does the whole flow (its
// browser page, its device code, its key prompt) and keeps what it gets in its own files; Misty
// never reads, keeps or forwards a token.
//
// Most engines have a login command that opens the browser and exits (`sign_in_plans.rs`), so the
// dialog says in a sentence what to do on the page. Where the CLI shows a page and waits for its
// code (Claude Code, Antigravity), the dialog asks for the code in a plain field and
// `engine_cli_sign_in_code` types it, then Return, into the terminal; the code goes only to the pty,
// never into a log, an error or anything kept.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use misty_core::pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use serde_json::json;
use tauri::Emitter;

use super::support;

const OUTPUT: &str = "engine-cli://sign-in-output";
const CLOSED: &str = "engine-cli://sign-in-closed";
const MOST_OPEN: usize = 4;
const SCREEN_QUIET: Duration = Duration::from_millis(450);
const SCREEN_BUSY: Duration = Duration::from_secs(3);
const SCREEN_DEADLINE: Duration = Duration::from_secs(20);
// A sign-in that is still open after this long is stale (a page left unfinished, a window closed
// without closing it): its program is stopped, which frees its place among the few that may be open.
const SESSION_LIMIT: Duration = Duration::from_secs(10 * 60);
const SESSION_CHECK: Duration = Duration::from_secs(5);

#[path = "sign_in_plans.rs"]
mod plans;
pub use plans::remembered_sign_in;
pub use plans::Asks;
use plans::{pasted_code, remembers_sign_in, shown_command, sign_in_plan, Plan};

const CODE_PAUSE: Duration = Duration::from_millis(120);

struct Session {
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
    window: String,
    printed: AtomicUsize,
    first_output: Mutex<Option<Instant>>,
    last_output: Mutex<Option<Instant>>,
    ended: AtomicBool,
    remember: Option<(String, bool)>,
    remember_profile: Option<(String, String, bool)>,
    asks: Asks,
}

impl Session {
    fn record(&self) {
        if let Some((engine, profile_id, signed_in)) = &self.remember_profile {
            let _ = crate::engines::account_profiles::record_profile_sign_in(
                engine, profile_id, *signed_in, None,
            );
            return;
        }
        if let Some((engine, signed_in)) = &self.remember {
            let _ = crate::config::engine_support::settings::set_signed_in_here(engine, *signed_in);
        }
    }
}

impl Session {
    fn kill(&self) {
        let _ = lock(&self.child).kill();
    }

    fn type_line(&self, line: &str) -> Result<(), String> {
        let mut writer = lock(&self.writer);
        writer
            .write_all(format!("{line}\r").as_bytes())
            .and_then(|()| writer.flush())
            .map_err(|error| error.to_string())
    }
}

static OPEN: LazyLock<Mutex<HashMap<String, Arc<Session>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn open() -> MutexGuard<'static, HashMap<String, Arc<Session>>> {
    lock(&OPEN)
}

fn owned(webview: &tauri::Webview, id: &str) -> Result<Option<Arc<Session>>, String> {
    let Some(session) = open().get(id).cloned() else {
        return Ok(None);
    };
    if session.window != webview.label() {
        return Err("That sign-in belongs to another window.".into());
    }
    Ok(Some(session))
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        cols: cols.clamp(20, 400),
        rows: rows.clamp(5, 200),
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn take_text(held: &mut Vec<u8>) -> String {
    match std::str::from_utf8(held) {
        Ok(text) => {
            let text = text.to_string();
            held.clear();
            text
        }
        Err(error) if error.error_len().is_none() => {
            let good = error.valid_up_to();
            let text = String::from_utf8_lossy(&held[..good]).into_owned();
            held.drain(..good);
            text
        }
        Err(_) => {
            let text = String::from_utf8_lossy(held).into_owned();
            held.clear();
            text
        }
    }
}

fn pump(
    app: tauri::AppHandle,
    id: String,
    session: Arc<Session>,
    mut reader: Box<dyn Read + Send>,
) {
    std::thread::spawn(move || {
        let mut held = Vec::new();
        let mut chunk = [0_u8; 8192];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    let now = Instant::now();
                    lock(&session.first_output).get_or_insert(now);
                    *lock(&session.last_output) = Some(now);
                    session.printed.fetch_add(read, Ordering::Relaxed);
                    held.extend_from_slice(&chunk[..read]);
                    let data = take_text(&mut held);
                    if !data.is_empty() {
                        let _ = app.emit_to(
                            session.window.as_str(),
                            OUTPUT,
                            json!({ "id": id, "data": data }),
                        );
                    }
                }
            }
        }
        session.ended.store(true, Ordering::Relaxed);
        let ok = lock(&session.child)
            .wait()
            .map(|status| status.success())
            .unwrap_or(false);
        if ok {
            session.record();
        }
        let current = {
            let mut held = open();
            let current = held
                .get(&id)
                .is_some_and(|current| Arc::ptr_eq(current, &session));
            if current {
                held.remove(&id);
            }
            current
        };
        if current {
            let _ = app.emit_to(
                session.window.as_str(),
                CLOSED,
                json!({ "id": id, "ok": ok }),
            );
        }
    });
}

fn expire_when_stale(session: Arc<Session>) {
    std::thread::spawn(move || {
        let started = Instant::now();
        while started.elapsed() < SESSION_LIMIT {
            std::thread::sleep(SESSION_CHECK);
            if session.ended.load(Ordering::Relaxed) {
                return;
            }
        }
        // Stopping the program ends its terminal, and `pump` then removes the session and tells
        // the dialog the sign-in didn't finish.
        session.kill();
    });
}

fn type_when_ready(session: Arc<Session>, line: String) {
    std::thread::spawn(move || {
        let started = Instant::now();
        while started.elapsed() < SCREEN_DEADLINE {
            std::thread::sleep(Duration::from_millis(100));
            if session.ended.load(Ordering::Relaxed) {
                return;
            }
            let (Some(first), Some(last)) =
                (*lock(&session.first_output), *lock(&session.last_output))
            else {
                continue;
            };
            if last.elapsed() >= SCREEN_QUIET || first.elapsed() >= SCREEN_BUSY {
                let _ = session.type_line(&line);
                return;
            }
        }
    });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignInStarted {
    pub command: String,
    pub asks: Asks,
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn engine_cli_sign_in(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    engine: String,
    id: String,
    sign_out: Option<bool>,
    profile_id: Option<String>,
    cols: u16,
    rows: u16,
) -> Result<SignInStarted, String> {
    let engine = super::checked_engine(&engine)?;
    if id.is_empty() || id.len() > 128 {
        return Err("That isn't a sign-in.".into());
    }
    let sign_out = sign_out.unwrap_or(false);
    let program = super::engine_bin(&engine);
    let plan = sign_in_plan(&engine, sign_out)?;
    let profile_id = profile_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let (extra_env, unset_env, remember, remember_profile) = match profile_id {
        Some(pid) => {
            let (set_env, unset_env) =
                crate::engines::account_profiles::prepare_sign_in_env(&engine, &pid)?;
            (
                set_env,
                unset_env,
                None,
                Some((engine.clone(), pid, !sign_out)),
            )
        }
        None => (
            Vec::new(),
            Vec::new(),
            remembers_sign_in(&engine).then(|| (engine.clone(), !sign_out)),
            None,
        ),
    };
    spawn_session(
        &app,
        &webview,
        &id,
        &engine,
        &program,
        &plan,
        &extra_env,
        &unset_env,
        remember,
        remember_profile,
        cols,
        rows,
    )?;
    let name = std::path::Path::new(&program)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or(program);
    Ok(SignInStarted {
        command: shown_command(&name, &plan),
        asks: plan.asks,
    })
}

#[allow(clippy::too_many_arguments)]
fn spawn_session(
    app: &tauri::AppHandle,
    webview: &tauri::Webview,
    id: &str,
    name: &str,
    program: &str,
    plan: &Plan,
    extra_env: &[(String, String)],
    unset_env: &[String],
    remember: Option<(String, bool)>,
    remember_profile: Option<(String, String, bool)>,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    {
        let held = open();
        if held.contains_key(id) {
            return Err("That terminal is already running.".into());
        }
        if held.len() >= MOST_OPEN {
            return Err("Close the other sign-in first.".into());
        }
    }
    let pair = native_pty_system()
        .openpty(size(cols, rows))
        .map_err(|error| format!("A terminal could not be opened: {error}"))?;
    #[cfg(windows)]
    let mut command = {
        let wrapper = std::path::Path::new(program)
            .extension()
            .and_then(|ending| ending.to_str())
            .is_some_and(|ending| {
                ending.eq_ignore_ascii_case("cmd") || ending.eq_ignore_ascii_case("bat")
            });
        if wrapper {
            let mut command = CommandBuilder::new("cmd");
            command.arg("/c");
            command.arg(program);
            command
        } else {
            CommandBuilder::new(program)
        }
    };
    #[cfg(not(windows))]
    let mut command = CommandBuilder::new(program);
    command.args(&plan.args);
    command.cwd(support::home_dir());
    for (key, value) in support::child_env() {
        command.env(key, value);
    }
    for key in unset_env {
        command.env_remove(key);
    }
    for (key, value) in extra_env {
        command.env(key, value);
    }
    command.env("TERM", "xterm-256color");
    command.env("COLORTERM", "truecolor");
    let child = pair
        .slave
        .spawn_command(command)
        .map_err(|error| format!("{name} could not be started: {error}"))?;
    drop(pair.slave);
    let reader = pair
        .master
        .try_clone_reader()
        .map_err(|error| error.to_string())?;
    let writer = pair
        .master
        .take_writer()
        .map_err(|error| error.to_string())?;
    let session = Arc::new(Session {
        master: Mutex::new(pair.master),
        writer: Mutex::new(writer),
        child: Mutex::new(child),
        window: webview.label().to_string(),
        printed: AtomicUsize::new(0),
        first_output: Mutex::new(None),
        last_output: Mutex::new(None),
        ended: AtomicBool::new(false),
        remember,
        remember_profile,
        asks: plan.asks,
    });
    open().insert(id.to_string(), Arc::clone(&session));
    pump(app.clone(), id.to_string(), Arc::clone(&session), reader);
    expire_when_stale(Arc::clone(&session));
    if let Some(line) = plan.then_type.clone() {
        type_when_ready(session, line);
    }
    Ok(())
}

#[tauri::command]
pub async fn engine_cli_sign_in_write(
    webview: tauri::Webview,
    id: String,
    data: String,
) -> Result<(), String> {
    let session = owned(&webview, &id)?.ok_or("That sign-in has ended.")?;
    tokio::task::spawn_blocking(move || {
        let mut writer = lock(&session.writer);
        writer
            .write_all(data.as_bytes())
            .and_then(|()| writer.flush())
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn engine_cli_sign_in_code(
    webview: tauri::Webview,
    id: String,
    code: String,
) -> Result<(), String> {
    let session = owned(&webview, &id)?
        .filter(|session| !session.ended.load(Ordering::Relaxed))
        .ok_or("That sign-in has ended. Close this and try again.")?;
    if session.asks != Asks::Code {
        return Err("This sign-in doesn't take a code.".into());
    }
    let code = pasted_code(&code)?.to_owned();
    tokio::task::spawn_blocking(move || {
        let mut writer = lock(&session.writer);
        send_code(&mut **writer, &code, CODE_PAUSE)
            .map_err(|_| "The code couldn't reach the sign-in. Try again.".to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

fn send_code(writer: &mut dyn Write, code: &str, pause: Duration) -> std::io::Result<()> {
    writer.write_all(code.as_bytes())?;
    writer.flush()?;
    std::thread::sleep(pause);
    writer.write_all(b"\r")?;
    writer.flush()
}

#[tauri::command]
pub fn engine_cli_sign_in_resize(
    webview: tauri::Webview,
    id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let Some(session) = owned(&webview, &id)? else {
        return Ok(());
    };
    let master = lock(&session.master);
    master
        .resize(size(cols, rows))
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn engine_cli_sign_in_close(
    webview: tauri::Webview,
    id: String,
    done: Option<bool>,
) -> Result<(), String> {
    if owned(&webview, &id)?.is_none() {
        return Ok(());
    }
    if let Some(session) = open().remove(&id) {
        session.kill();
        if done == Some(true) && session.asks == Asks::Menu {
            session.record();
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "sign_in_tests.rs"]
mod tests;
