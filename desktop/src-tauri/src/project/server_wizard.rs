//! Sets up a person's own Misty server from this computer: a checklist that says what is wrong and how to fix it.
//!
//! It works before anyone signs in, so nothing here needs an account. Tokens go straight from this computer to the
//! person's server, and to Cloudflare to test them. None of them is kept, logged or put in an event.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::Emitter as _;

use super::person_window;
use crate::files::blocking;

mod access;
mod calls;
mod checks;
mod cloudflare;
mod install;
mod remote;
mod settings;
mod ssh_key;

pub use access::{OwnerCode, Recovery};
pub use install::Done;
use install::{Action, Install, Job, Site};
use remote::Host;
pub use ssh_key::PublicKey;

const EVENT: &str = "misty://server-wizard";
const SAVED: &str = "server_wizard.json";
const MOST_SAVED: usize = 20;
const LONGEST: usize = 300;
/// Cloudflare opens this for the account the person picks.
const TOKEN_URL: &str = "https://dash.cloudflare.com/?to=/:account/api-tokens";

/// Something wrong and how to fix it, both in words anyone can act on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    what: String,
    fix: String,
}

impl Problem {
    fn new(what: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            what: what.into(),
            fix: fix.into(),
        }
    }

    fn sentence(&self) -> String {
        format!("{} {}", self.what, self.fix)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WizardStep {
    Start,
    Server,
    Domain,
    Cloudflare,
    Install,
    Calls,
    Recovery,
    Owner,
}

/// How far someone got with one server. Only these fields are kept, so a secret can't slip in with them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    #[serde(default)]
    address: String,
    #[serde(default)]
    hostname: String,
    #[serde(default)]
    owner_email: String,
    step: WizardStep,
    #[serde(default)]
    done: Vec<WizardStep>,
    #[serde(default)]
    version: String,
    #[serde(default)]
    updated_at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WizardState {
    saved: Vec<Progress>,
    token_url: &'static str,
    token_permissions: Vec<cloudflare::Permission>,
    ports: Vec<calls::Port>,
}

#[derive(Debug, Serialize)]
pub struct Check {
    ok: bool,
    problems: Vec<Problem>,
    facts: Value,
}

#[derive(Serialize)]
pub struct SavedFile {
    path: Option<String>,
}

impl Check {
    fn of(facts: impl Serialize, problems: Vec<Problem>) -> Self {
        Self {
            ok: problems.is_empty(),
            problems,
            facts: serde_json::to_value(facts).unwrap_or_default(),
        }
    }
}

/// Misty's own folder, the same one whoever is signed in.
fn folder() -> Result<PathBuf, String> {
    misty_core::files::paths::misty_home_dir()
        .ok_or_else(|| "Misty can\u{2019}t find its own folder.".into())
}

fn read_saved(folder: &Path) -> Vec<Progress> {
    misty_core::files::fs::read(folder.join(SAVED))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_saved(folder: &Path, saved: &[Progress]) -> Result<(), String> {
    let failed = |error: &dyn std::fmt::Display| {
        format!("Misty couldn\u{2019}t save where you are: {error}")
    };
    let text = serde_json::to_vec(saved).map_err(|error| failed(&error))?;
    misty_core::files::fs::create_dir_all(folder).map_err(|error| failed(&error))?;
    let part = folder.join(format!("{SAVED}.part"));
    misty_core::files::fs::write(&part, text).map_err(|error| failed(&error))?;
    misty_core::files::fs::rename(&part, folder.join(SAVED)).map_err(|error| failed(&error))
}

fn save(folder: &Path, mut progress: Progress, now: i64) -> Result<Vec<Progress>, String> {
    let texts = [
        &progress.address,
        &progress.hostname,
        &progress.owner_email,
        &progress.version,
    ];
    if texts
        .iter()
        .any(|text| text.len() > LONGEST || text.chars().any(char::is_control))
    {
        return Err("Misty couldn\u{2019}t save where you are. Check what you typed.".into());
    }
    progress.updated_at = now;
    let mut saved = read_saved(folder);
    // The first save with an address takes the place of the one from before there was a server.
    saved.retain(|kept| {
        kept.address != progress.address
            && (progress.address.is_empty() || !kept.address.is_empty())
    });
    saved.insert(0, progress);
    saved.sort_by_key(|kept| std::cmp::Reverse(kept.updated_at));
    saved.truncate(MOST_SAVED);
    write_saved(folder, &saved)?;
    Ok(saved)
}

/// Two saves at once would each lose the other's.
static SAVING: Mutex<()> = Mutex::new(());

#[tauri::command]
pub async fn server_wizard_state(webview: tauri::Webview) -> Result<WizardState, String> {
    person_window(&webview)?;
    let saved = blocking(|| Ok(read_saved(&folder()?))).await?;
    Ok(WizardState {
        saved,
        token_url: TOKEN_URL,
        token_permissions: cloudflare::PERMISSIONS.to_vec(),
        ports: calls::PORTS.to_vec(),
    })
}

#[tauri::command]
pub async fn server_wizard_save(
    webview: tauri::Webview,
    progress: Progress,
) -> Result<Vec<Progress>, String> {
    person_window(&webview)?;
    blocking(move || {
        let _saving = SAVING.lock().unwrap_or_else(PoisonError::into_inner);
        save(&folder()?, progress, chrono::Utc::now().timestamp_millis())
    })
    .await
}

/// Forgets how far the wizard got. The server itself stays as it is.
#[tauri::command]
pub async fn server_wizard_forget(
    webview: tauri::Webview,
    address: String,
) -> Result<Vec<Progress>, String> {
    person_window(&webview)?;
    blocking(move || {
        let _saving = SAVING.lock().unwrap_or_else(PoisonError::into_inner);
        let folder = folder()?;
        let mut saved = read_saved(&folder);
        saved.retain(|kept| kept.address != address);
        write_saved(&folder, &saved)?;
        Ok(saved)
    })
    .await
}

async fn host(address: &str) -> Result<Host, Problem> {
    let folder = folder().map_err(|why| Problem::new(why, "Start Misty again, then try again."))?;
    Host::at(address, &folder)
        .await
        .map_err(|trouble| trouble.problem(address))
}

async fn check(step: &str, input: &Value) -> Result<Check, String> {
    let text = |name: &str| input[name].as_str().unwrap_or_default();
    let address = text("address").trim();
    Ok(match step {
        "server" => match host(address).await {
            Ok(host) => {
                let looked = checks::server(&host, address).await;
                Check::of(looked.facts, looked.problems)
            }
            Err(problem) => Check::of(checks::ServerFacts::default(), vec![problem]),
        },
        "health" => {
            let facts = match host(address).await {
                Ok(host) => checks::health(&host, address).await,
                Err(problem) => Err(problem),
            };
            match facts {
                Ok(facts) => {
                    let problems = checks::health_problems(&facts);
                    Check::of(facts, problems)
                }
                Err(problem) => Check::of(checks::HealthFacts::default(), vec![problem]),
            }
        }
        "calls" => match host(address).await {
            Ok(host) => {
                let (facts, problems) = calls::ports(&host).await;
                Check::of(facts, problems)
            }
            Err(problem) => Check::of(calls::CallFacts::default(), vec![problem]),
        },
        "domain" => match cloudflare::checked_hostname(text("hostname")) {
            Ok(hostname) => {
                let (facts, problems) = cloudflare::domain(cloudflare::DNS, &hostname).await;
                Check::of(facts, problems)
            }
            Err(problem) => Check::of(cloudflare::DomainFacts::default(), vec![problem]),
        },
        "cloudflare" => match cloudflare::checked_hostname(text("hostname")) {
            Ok(hostname) => {
                let (facts, problems) =
                    cloudflare::token(cloudflare::API, &hostname, text("token")).await;
                Check::of(facts, problems)
            }
            Err(problem) => Check::of(cloudflare::TokenFacts::default(), vec![problem]),
        },
        _ => return Err("Misty has no such check.".into()),
    })
}

/// Checks one step of the wizard, or how an installed server is doing. It changes nothing anywhere.
#[tauri::command]
pub async fn server_wizard_check(
    webview: tauri::Webview,
    step: String,
    input: Value,
) -> Result<Check, String> {
    person_window(&webview)?;
    check(&step, &input).await
}

/// The person compared the server's key and said it is right.
#[tauri::command]
pub async fn server_wizard_trust(
    webview: tauri::Webview,
    address: String,
    fingerprint: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let address = address.trim();
    host(address)
        .await
        .map_err(|problem| problem.sentence())?
        .trust(&fingerprint)
        .await
}

#[tauri::command]
pub async fn server_wizard_ssh_key(
    webview: tauri::Webview,
    create: bool,
) -> Result<PublicKey, String> {
    person_window(&webview)?;
    let home = dirs::home_dir().ok_or("Misty can\u{2019}t find your home folder.")?;
    ssh_key::find(&home.join(".ssh"), create).await
}

/// One thing at a time on each server, so an update can't run into an install.
struct Busy(String);

static BUSY: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

impl Busy {
    fn on(address: &str) -> Result<Self, String> {
        let new = BUSY
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(address.to_owned());
        new.then(|| Self(address.to_owned())).ok_or_else(|| {
            format!("Misty is already working on {address}. Wait until that is done.")
        })
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.0);
    }
}

fn refused(problem: Problem) -> Done {
    Done {
        problems: vec![problem],
        ..Done::default()
    }
}

enum Work {
    Install {
        hostname: String,
        token: String,
        owner_email: Option<String>,
        version: Option<String>,
    },
    Update(Option<String>),
    Backup,
    Google {
        id: String,
        secret: String,
    },
}

async fn work(app: tauri::AppHandle, address: String, work: Work) -> Result<Done, String> {
    let _busy = Busy::on(address.trim())?;
    let host = match host(&address).await {
        Ok(host) => host,
        Err(problem) => return Ok(refused(problem)),
    };
    let tell = |event| {
        let _ = app.emit(EVENT, event);
    };
    let job = |action| Job::new(&host, &address, action, &tell, Site::default());
    Ok(match work {
        Work::Install {
            hostname,
            token,
            owner_email,
            version,
        } => {
            let hostname = match cloudflare::checked_hostname(&hostname) {
                Ok(hostname) => hostname,
                Err(problem) => return Ok(refused(problem)),
            };
            let token = match token.trim() {
                "" => "",
                token => match cloudflare::checked_token(token) {
                    Ok(token) => token,
                    Err(problem) => return Ok(refused(problem)),
                },
            };
            let owner_email = owner_email
                .as_deref()
                .map(str::trim)
                .filter(|email| !email.is_empty());
            if owner_email.is_some_and(|email| !is_email(email)) {
                return Ok(refused(Problem::new(
                    "That isn\u{2019}t an email address.",
                    "Check the owner\u{2019}s email address, or leave it out.",
                )));
            }
            job(Action::Install)
                .install(Install {
                    hostname: &hostname,
                    token,
                    owner_email,
                    version: version.as_deref(),
                })
                .await
        }
        Work::Update(version) => {
            job(Action::Update)
                .update(version.as_deref().unwrap_or_default())
                .await
        }
        Work::Backup => job(Action::Backup).backup().await,
        Work::Google { id, secret } => job(Action::Google).google(id.trim(), secret.trim()).await,
    })
}

fn is_email(text: &str) -> bool {
    text.len() <= 254
        && text.split_once('@').is_some_and(|(name, domain)| {
            !name.is_empty() && domain.contains('.') && !domain.contains('@')
        })
        && !text.chars().any(|ch| {
            ch.is_whitespace() || ch.is_control() || matches!(ch, '\'' | '"' | '\\' | '#' | ';')
        })
}

/// Installs Misty on the server. The person pressed Install under what it says it will do.
#[tauri::command]
pub async fn server_wizard_install(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    address: String,
    hostname: String,
    token: String,
    owner_email: Option<String>,
    version: Option<String>,
) -> Result<Done, String> {
    person_window(&webview)?;
    let install = Work::Install {
        hostname,
        token,
        owner_email,
        version,
    };
    work(app, address, install).await
}

#[tauri::command]
pub async fn server_wizard_update(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    address: String,
    version: Option<String>,
) -> Result<Done, String> {
    person_window(&webview)?;
    work(app, address, Work::Update(version)).await
}

#[tauri::command]
pub async fn server_wizard_backup(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    address: String,
) -> Result<Done, String> {
    person_window(&webview)?;
    work(app, address, Work::Backup).await
}

#[tauri::command]
pub async fn server_wizard_google(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    address: String,
    client_id: String,
    client_secret: String,
) -> Result<Done, String> {
    person_window(&webview)?;
    let google = Work::Google {
        id: client_id,
        secret: client_secret,
    };
    work(app, address, google).await
}

async fn recovery_of(address: &str) -> Result<Recovery, String> {
    let address = address.trim();
    let host = host(address).await.map_err(|problem| problem.sentence())?;
    access::recovery(&host, address).await
}

#[tauri::command]
pub async fn server_wizard_recovery(
    webview: tauri::Webview,
    address: String,
) -> Result<Recovery, String> {
    person_window(&webview)?;
    recovery_of(&address).await
}

/// Saves the recovery secret where the person chooses, readable by them alone.
#[tauri::command]
pub async fn server_wizard_recovery_save(
    webview: tauri::Webview,
    address: String,
) -> Result<SavedFile, String> {
    use tauri_plugin_dialog::DialogExt as _;
    person_window(&webview)?;
    let recovery = recovery_of(&address).await?;
    let (send, receive) = tokio::sync::oneshot::channel();
    let window = webview.window();
    webview
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Save the recovery secret")
        .set_file_name(format!("misty-recovery-{}.txt", recovery.hostname))
        .save_file(move |picked| {
            let _ = send.send(picked.and_then(|path| path.into_path().ok()));
        });
    let Some(path) = receive.await.unwrap_or(None) else {
        return Ok(SavedFile { path: None });
    };
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    blocking(move || {
        misty_core::files::allow_picked_file(&path, misty_core::files::Access::Write);
        write_private(&path, &access::recovery_file(&recovery, &day))
            .map_err(|error| format!("Misty couldn\u{2019}t save the file: {error}"))?;
        Ok(SavedFile {
            path: Some(path.to_string_lossy().into_owned()),
        })
    })
    .await
}

/// The file is private before anything is in it.
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    misty_core::files::fs::write(path, "")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        misty_core::files::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    misty_core::files::fs::write(path, text)
}

/// A new one-time code that makes someone the server's owner. Asking again ends the last one.
#[tauri::command]
pub async fn server_wizard_owner_code(
    webview: tauri::Webview,
    address: String,
) -> Result<OwnerCode, String> {
    person_window(&webview)?;
    let address = address.trim();
    let host = host(address).await.map_err(|problem| problem.sentence())?;
    access::owner_code(&host, address).await
}

#[cfg(test)]
#[path = "server_wizard_tests.rs"]
mod tests;
