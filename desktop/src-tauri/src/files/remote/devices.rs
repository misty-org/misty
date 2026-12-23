//! The person's answer for each of their other devices: may it open and change files here. It is
//! kept on this computer for one device and one key, under a scope no page, backup or restore can
//! reach. A device with another key is asked about again, and one taken off the account loses its
//! answer. A yes is only ever written by the dialog here.
use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use storage::store::Store;
use tauri::{AppHandle, Emitter};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

use super::{Desk, Refusal};
use crate::files::{blocking, db::now_ms, person_window};
use crate::permissions::Asking;

pub(crate) const EVENT: &str = "files://devices";
const SCOPE: &str = "grant:device:";
const ASKING: &str = "grant:device";
const LONGEST_NAME: usize = 64;
const LONGEST_ID: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Answer {
    pub(crate) jkt: String,
    pub(crate) name: String,
    pub(crate) allowed: bool,
    pub(crate) at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Membership {
    Member(String),
    /// The account no longer has it.
    Removed,
    /// The server couldn't be asked just now.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Question {
    pub(crate) account: String,
    pub(crate) device: String,
    pub(crate) jkt: String,
    pub(crate) name: String,
}

fn scope_of(account: &str, device: &str) -> String {
    format!("{SCOPE}{account}:{device}")
}

fn trouble(error: impl std::fmt::Display) -> String {
    format!("Misty couldn't read which devices may open files here: {error}")
}

pub(super) fn kept(store: &Store, account: &str, device: &str) -> Result<Option<Answer>, String> {
    let connection = store.connect().map_err(trouble)?;
    let document: Option<String> = connection
        .query_row(
            "SELECT document FROM settings_state WHERE scope = ?1",
            [scope_of(account, device)],
            |row| row.get(0),
        )
        .optional()
        .map_err(trouble)?;
    Ok(document.and_then(|text| serde_json::from_str(&text).ok()))
}

pub(super) fn keep(
    store: &Store,
    account: &str,
    device: &str,
    answer: &Answer,
) -> Result<(), String> {
    let document = serde_json::to_string(answer).map_err(trouble)?;
    let connection = store.connect().map_err(trouble)?;
    connection
        .execute(
            "INSERT INTO settings_state (scope, revision, document) VALUES (?1, 1, ?2)
             ON CONFLICT(scope) DO UPDATE SET revision = revision + 1, document = excluded.document",
            params![scope_of(account, device), document],
        )
        .map_err(trouble)?;
    Ok(())
}

pub(super) fn forget(store: &Store, account: &str, device: &str) -> Result<(), String> {
    let connection = store.connect().map_err(trouble)?;
    connection
        .execute(
            "DELETE FROM settings_state WHERE scope = ?1",
            [scope_of(account, device)],
        )
        .map_err(trouble)?;
    Ok(())
}

pub(super) fn all(store: &Store, account: &str) -> Result<Vec<(String, Answer)>, String> {
    let connection = store.connect().map_err(trouble)?;
    let prefix = scope_of(account, "");
    let mut statement = connection
        .prepare("SELECT scope, document FROM settings_state WHERE substr(scope, 1, ?2) = ?1")
        .map_err(trouble)?;
    let rows = statement
        .query_map(params![prefix, prefix.chars().count() as i64], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(trouble)?;
    let mut answers = Vec::new();
    for row in rows {
        let (scope, document) = row.map_err(trouble)?;
        if let Ok(answer) = serde_json::from_str::<Answer>(&document) {
            answers.push((scope[prefix.len()..].to_owned(), answer));
        }
    }
    answers.sort_by_key(|(_, answer)| answer.name.to_lowercase());
    Ok(answers)
}

/// Takes the answer from every device the account no longer has.
pub(super) fn forget_removed(store: &Store, account: &str, members: &[(String, String)]) {
    let Ok(answers) = all(store, account) else {
        return;
    };
    for (device, _) in answers {
        if !members.iter().any(|(member, _)| *member == device) {
            // Only once the yes is gone can nothing new start after the stop.
            if let Err(error) = forget(store, account, &device) {
                eprintln!("{error}");
            }
            super::work::stop_for(&device);
        }
    }
}

fn shown_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}'))
        .take(LONGEST_NAME)
        .collect();
    let clean = clean.trim();
    if clean.is_empty() {
        "another device".to_owned()
    } else {
        clean.to_owned()
    }
}

fn refused() -> Refusal {
    Refusal::new(
        "device_refused",
        "That computer doesn't let this device open its files. Change that in its Settings, under Files.",
    )
}

pub(super) fn check(
    desk: &dyn Desk,
    store: &Store,
    account: &str,
    device: &str,
    jkt: &str,
    ask: bool,
) -> Result<(), Refusal> {
    let named = !device.is_empty()
        && device.len() <= LONGEST_ID
        && device
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
    if !named || jkt.is_empty() || jkt.len() > LONGEST_ID {
        return Err(refused());
    }
    let answer = kept(store, account, device).map_err(|error| Refusal::new("failed", error))?;
    let name = match desk.membership(device) {
        Membership::Removed => {
            let _ = forget(store, account, device);
            return Err(refused());
        }
        Membership::Member(name) => shown_name(&name),
        Membership::Unknown => shown_name(answer.as_ref().map_or("", |kept| &kept.name)),
    };
    match answer {
        Some(answer) if answer.jkt == jkt && answer.allowed => Ok(()),
        Some(answer) if answer.jkt == jkt => Err(refused()),
        _ => {
            if ask {
                desk.ask(Question {
                    account: account.to_owned(),
                    device: device.to_owned(),
                    jkt: jkt.to_owned(),
                    name,
                });
            }
            Err(Refusal::new(
                "device_waiting",
                "Say yes on that computer to open its files here.",
            ))
        }
    }
}

/// Asks with `show`, one question at a time in the whole app, and keeps what the person said. A
/// question that ends without an answer, as when Misty quits, keeps nothing.
pub(super) fn ask_with(
    store: Store,
    question: Question,
    show: impl FnOnce(&Question) -> Option<bool> + Send + 'static,
    done: impl FnOnce(Option<bool>) + Send + 'static,
) -> bool {
    let Some(asking) = Asking::start(ASKING) else {
        return false;
    };
    std::thread::spawn(move || {
        let said = show(&question);
        if let Some(allowed) = said {
            let answer = Answer {
                jkt: question.jkt,
                name: question.name,
                allowed,
                at: now_ms(),
            };
            if let Err(error) = keep(&store, &question.account, &question.device, &answer) {
                eprintln!("{error}");
            }
            if !allowed {
                super::work::stop_for(&question.device);
            }
        }
        drop(asking);
        done(said);
    });
    true
}

fn show(app: &AppHandle, question: &Question) -> Option<bool> {
    let (send, receive) = std::sync::mpsc::channel();
    app.dialog()
        .message(
            "It can show, copy and change the files you can reach here, and move them to the Trash. You can change your answer in Settings, under Files.",
        )
        .title(format!(
            "Let {} open and change files on this computer?",
            question.name
        ))
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Allow".into(),
            "Don't allow".into(),
        ))
        .show(move |allowed| {
            let _ = send.send(allowed);
        });
    receive.recv().ok()
}

struct Members {
    account: String,
    at: Instant,
    /// Empty when the server couldn't be asked.
    list: Option<Vec<(String, String)>>,
}

static MEMBERS: Mutex<Option<Members>> = Mutex::new(None);
const FRESH: Duration = Duration::from_secs(5 * 60);
/// A device that isn't in the list may just have joined, but the server isn't asked each time.
const LOOK_AGAIN: Duration = Duration::from_secs(10);
const SERVER_WAIT: Duration = Duration::from_secs(8);

#[derive(Deserialize)]
struct DeviceRow {
    id: String,
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
struct DeviceRows {
    devices: Vec<DeviceRow>,
}

/// Asks the server which devices the account has, and drops the answers of those it hasn't.
fn look_up(store: &Store, account: &str) -> Option<Vec<(String, String)>> {
    let server = crate::server_api::active().ok()?;
    let rows = tauri::async_runtime::block_on(async {
        tokio::time::timeout(
            SERVER_WAIT,
            server.json::<DeviceRows>(reqwest::Method::GET, "/me/devices", None),
        )
        .await
    });
    let list = rows.ok()?.ok().map(|rows| {
        rows.devices
            .into_iter()
            .map(|row| (row.id, row.name))
            .collect::<Vec<_>>()
    });
    // It belongs to the account that is signed in now, which may be another one by this time.
    let list = list.filter(|_| crate::server_api::account().as_deref() == Some(account));
    if let Some(list) = &list {
        forget_removed(store, account, list);
    }
    *MEMBERS.lock().unwrap_or_else(PoisonError::into_inner) = Some(Members {
        account: account.to_owned(),
        at: Instant::now(),
        list: list.clone(),
    });
    list
}

fn membership_in(list: Option<&[(String, String)]>, device: &str) -> Membership {
    match list {
        None => Membership::Unknown,
        Some(list) => list
            .iter()
            .find(|(id, _)| id == device)
            .map_or(Membership::Removed, |(_, name)| {
                Membership::Member(name.clone())
            }),
    }
}

fn membership(store: &Store, account: &str, device: &str) -> Membership {
    {
        let known = MEMBERS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = known.as_ref().filter(|known| known.account == account) {
            let found = membership_in(known.list.as_deref(), device);
            let lasts = match found {
                Membership::Member(_) => FRESH,
                _ => LOOK_AGAIN,
            };
            if known.at.elapsed() < lasts {
                return found;
            }
        }
    }
    membership_in(look_up(store, account).as_deref(), device)
}

/// The running app, as the checks see it.
pub(crate) struct Here;

impl Desk for Here {
    fn store(&self) -> Option<Store> {
        crate::server_api::store()
    }

    fn account(&self) -> Option<String> {
        crate::server_api::account()
    }

    fn membership(&self, device: &str) -> Membership {
        match (self.store(), self.account()) {
            (Some(store), Some(account)) => membership(&store, &account, device),
            _ => Membership::Unknown,
        }
    }

    fn ask(&self, question: Question) {
        let (Ok(app), Some(store)) = (crate::files::app(), self.store()) else {
            return;
        };
        ask_with(
            store,
            question,
            move |question| show(app, question),
            move |_| told(app),
        );
    }
}

fn told(app: &AppHandle) {
    let _ = app.emit(EVENT, ());
}

/// Looks once after Misty signs in or connects again, so a device taken off the account meanwhile
/// has lost its answer before it could be back.
pub(crate) fn look_for_removed() {
    if let (Some(store), Some(account)) = (Here.store(), Here.account()) {
        if all(&store, &account).is_ok_and(|answers| !answers.is_empty()) {
            look_up(&store, &account);
        }
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceAnswer {
    pub(super) device: String,
    pub(super) name: String,
    pub(super) allowed: bool,
    pub(super) at: i64,
}

pub(super) fn listed(
    store: &Store,
    account: &str,
    members: Option<&[(String, String)]>,
) -> Result<Vec<DeviceAnswer>, String> {
    Ok(all(store, account)?
        .into_iter()
        .map(|(device, answer)| {
            let name = match membership_in(members, &device) {
                Membership::Member(name) => shown_name(&name),
                _ => answer.name,
            };
            DeviceAnswer {
                device,
                name,
                allowed: answer.allowed,
                at: answer.at,
            }
        })
        .collect())
}

fn at_hand() -> Result<(Store, String), String> {
    Ok((
        Here.store().ok_or("Misty is still opening. Try again.")?,
        Here.account()
            .ok_or("Sign in to Misty to see your devices.")?,
    ))
}

#[tauri::command]
pub async fn files_devices(webview: tauri::Webview) -> Result<Vec<DeviceAnswer>, String> {
    person_window(&webview)?;
    blocking(|| {
        let (store, account) = at_hand()?;
        if all(&store, &account)?.is_empty() {
            return Ok(Vec::new());
        }
        let members = look_up(&store, &account);
        listed(&store, &account, members.as_deref())
    })
    .await
}

/// Asks again in the system's own dialog, and answers with what the person said there.
#[tauri::command]
pub async fn files_device_allow(
    app: AppHandle,
    webview: tauri::Webview,
    device: String,
) -> Result<bool, String> {
    person_window(&webview)?;
    blocking(move || {
        let (store, account) = at_hand()?;
        let answer = kept(&store, &account, &device)?
            .ok_or("That device hasn't asked for files here yet.")?;
        let question = Question {
            account,
            device,
            jkt: answer.jkt,
            name: answer.name,
        };
        let (send, receive) = std::sync::mpsc::channel();
        let shown = app.clone();
        let asked = ask_with(
            store,
            question,
            move |question| show(&shown, question),
            move |said| {
                told(&app);
                let _ = send.send(said);
            },
        );
        if !asked {
            return Err("Answer the question that is already open first.".into());
        }
        Ok(receive.recv().ok().flatten().unwrap_or(false))
    })
    .await
}

/// Turns the answer into a no, and stops what that device has running here.
pub(super) fn refuse(store: &Store, account: &str, device: &str) -> Result<(), String> {
    if let Some(answer) = kept(store, account, device)? {
        keep(
            store,
            account,
            device,
            &Answer {
                allowed: false,
                at: now_ms(),
                ..answer
            },
        )?;
    }
    super::work::stop_for(device);
    Ok(())
}

#[tauri::command]
pub async fn files_device_refuse(webview: tauri::Webview, device: String) -> Result<(), String> {
    person_window(&webview)?;
    blocking(move || {
        let (store, account) = at_hand()?;
        refuse(&store, &account, &device)
    })
    .await
}

/// Forgets the answer, so that device is asked about again the next time it wants files here.
#[tauri::command]
pub async fn files_device_forget(webview: tauri::Webview, device: String) -> Result<(), String> {
    person_window(&webview)?;
    blocking(move || {
        let (store, account) = at_hand()?;
        let forgotten = forget(&store, &account, &device);
        super::work::stop_for(&device);
        forgotten
    })
    .await
}
