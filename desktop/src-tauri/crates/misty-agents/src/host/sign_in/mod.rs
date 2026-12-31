//! Signs a computer without the desktop app in to its owner's account, from a terminal.

mod code;
mod commands;
mod confirm;
pub(crate) mod guard;
pub(crate) mod owner_session;
pub(crate) mod ssh;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use misty_core::auth::ProofKey;
use misty_core::protocol::{HostSettingsPatch, SessionPaths, StopRuns};
use serde::{Deserialize, Serialize};

use crate::host::remote::realtime::{self, Realtime, Vault};
use crate::host::settings::Settings;
use code::{Hello, Started, Tokens};
use confirm::{Introduced, Stranger, Trust};
use owner_session::{Caller, OwnerSession};

pub(crate) use commands::{read, run, USAGE};

const RECORD: &str = "computer.json";
const MOST_NAME: usize = 64;
const STOPPING: Duration = Duration::from_secs(5);

/// What a terminal needs to find this computer's host. It holds no secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    server: String,
    account: String,
    person: String,
    session: String,
    device_id: String,
    device_name: String,
    signed_in: bool,
}

type OpenVault = Box<dyn Fn(&SessionPaths) -> Result<Arc<dyn Vault>, String>>;

struct Computer {
    home: PathBuf,
    channel: String,
    open_vault: OpenVault,
}

impl Computer {
    fn paths(&self, session: &str) -> Result<SessionPaths, String> {
        SessionPaths::new(&self.home.join(".misty"), &self.channel, session)
    }

    fn record_path(&self) -> PathBuf {
        misty_core::protocol::paths::host_root(&self.home.join(".misty"), &self.channel)
            .join(RECORD)
    }

    fn last_record(&self) -> Option<Record> {
        crate::host::terminal::persist::io::load_json(&self.record_path())
    }

    fn record(&self) -> Result<Record, String> {
        self.last_record()
            .filter(|record| record.signed_in)
            .ok_or_else(|| {
                "this computer isn't signed in; run `misty-agents host sign-in --server <address>`"
                    .into()
            })
    }

    fn keep_record(&self, record: &Record) -> Result<(), String> {
        crate::host::terminal::persist::io::save_json_to_path(&self.record_path(), record)
            .map_err(|error| format!("couldn't keep this computer's record: {error}"))
    }

    fn check_signed_out(&self) -> Result<(), String> {
        match self.last_record().filter(|record| record.signed_in) {
            Some(record) => Err(format!(
                "this computer is already signed in to {} as {}; run `misty-agents host sign-out` first",
                shown(&record.server),
                shown(&record.person)
            )),
            None => Ok(()),
        }
    }

    async fn sign_in(
        &self,
        base: url::Url,
        name: &str,
        show: impl FnOnce(&Started),
        confirm: impl FnOnce(&str),
    ) -> Result<Record, String> {
        self.check_signed_out()?;
        let key = ProofKey::generate().map_err(|error| error.to_string())?;
        let caller = Caller::new(base, key)?;
        let started = code::start(&caller, name).await?;
        show(&started);
        let mut tokens = code::wait(&caller, &started).await?;
        let joined = self.join(&caller, &mut tokens, name, confirm).await;
        if joined.is_err() {
            caller.sign_out(&tokens.refresh).await;
        }
        joined
    }

    /// `confirm` shows the code that a trusted device of the account asks for, if the account has one.
    async fn join(
        &self,
        caller: &Caller,
        tokens: &mut Tokens,
        name: &str,
        confirm: impl FnOnce(&str),
    ) -> Result<Record, String> {
        let account = confirm::account(caller, tokens).await?;
        let server = realtime::origin_of(&caller.base);
        let session = misty_core::protocol::paths::session_name(&server, &account);
        let paths = self.paths(&session)?;
        let _held = crate::host::server::try_hold(&paths)
            .map_err(|error| error.to_string())?
            .ok_or("Misty is already running on this computer for that account")?;
        self.check_signed_out()?;
        let vault = (self.open_vault)(&paths)?;
        if Realtime::new(&session, vault.clone()).status().signed_in {
            return Err("Misty's app already signed this computer in to that account".into());
        }
        let mut device_id = match self.last_record() {
            Some(last) if last.server == server && last.account == account => last.device_id,
            _ => new_device_id()?,
        };
        let mut keys = confirm::Keys::of(vault.as_ref(), &account, &device_id)?;
        let mut introduced = confirm::introduce(caller, tokens, &keys, &device_id, name).await?;
        if matches!(introduced, Introduced::Taken) {
            device_id = new_device_id()?;
            keys = confirm::Keys::of(vault.as_ref(), &account, &device_id)?;
            introduced = confirm::introduce(caller, tokens, &keys, &device_id, name).await?;
        }
        match introduced {
            Introduced::Confirmed => {}
            Introduced::Waiting(code) => {
                confirm(&code);
                confirm::wait(caller, tokens).await?;
            }
            Introduced::Taken => {
                return Err("the server didn't add this computer to the account".into())
            }
        }
        let (_, person) = code::who(caller, &tokens.access).await?;
        if let Hello::Taken = code::say_hello(caller, &tokens.access, &device_id, name).await? {
            return Err("the server didn't add this computer to the account".into());
        }
        // Headless daemon sign-in enables remote_control by default so the device is immediately usable.
        set_remote_control(&paths, true)?;
        let record = Record {
            server,
            account,
            person,
            session,
            device_id,
            device_name: name.to_owned(),
            signed_in: true,
        };
        // They stay when the computer signs out: the account knows it by them.
        keys.keep(vault.as_ref(), &record.account, &record.device_id)
            .map_err(|error| format!("couldn't keep this computer's keys: {error}"))?;
        OwnerSession::store(
            vault.as_ref(),
            &record.session,
            caller,
            &record.account,
            &tokens.refresh,
        )
        .map_err(|error| format!("couldn't keep the sign-in: {error}"))?;
        if let Err(error) = self.keep_record(&record) {
            let _ = OwnerSession::forget(vault.as_ref(), &record.session);
            return Err(error);
        }
        Ok(record)
    }

    /// The account's devices that can't control this computer yet, and where to say they may.
    async fn strangers(&self, record: &Record) -> Result<(Trust, Vec<Stranger>), String> {
        let paths = self.paths(&record.session)?;
        let vault = (self.open_vault)(&paths)?;
        let owner = OwnerSession::load(&vault, &record.session)?
            .ok_or("this computer was signed out; sign in again")?;
        let devices = owner.get("/me/devices").await.map_err(code::said)?;
        let trust = crate::host::remote::device_trust::DeviceTrust::open(
            &paths.dir,
            &record.account,
            vault,
        );
        let known = trust.trusted_keys();
        let found = confirm::strangers(&devices, &record.device_id, |id, jkt| {
            trust.is_removed(id) || known.get(id).is_some_and(|key| key == jkt)
        });
        Ok((trust, found))
    }

    /// True when the server confirmed it.
    async fn sign_out(&self) -> Result<bool, String> {
        let record = self.record()?;
        let paths = self.paths(&record.session)?;
        if crate::host::terminal::session::session_info(&paths).running {
            crate::host::terminal::session::stop_session(&paths, StopRuns::End)?;
        }
        let _held = hold_soon(&paths).await?;
        let vault = (self.open_vault)(&paths)?;
        let confirmed = Realtime::new(&record.session, vault.clone())
            .sign_out()
            .await;
        OwnerSession::forget(vault.as_ref(), &record.session)
            .map_err(|error| format!("couldn't remove the sign-in: {error}"))?;
        set_remote_control(&paths, false)?;
        self.keep_record(&Record {
            signed_in: false,
            ..record
        })?;
        Ok(confirmed)
    }
}

async fn hold_soon(paths: &SessionPaths) -> Result<crate::host::server::Held, String> {
    let deadline = std::time::Instant::now() + STOPPING;
    loop {
        if let Some(held) =
            crate::host::server::try_hold(paths).map_err(|error| error.to_string())?
        {
            return Ok(held);
        }
        if std::time::Instant::now() >= deadline {
            return Err("Misty is still running on this computer; stop it and try again".into());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn set_remote_control(paths: &SessionPaths, on: bool) -> Result<(), String> {
    Settings::load(paths.dir.join("settings.json"))
        .apply(HostSettingsPatch {
            remote_control: Some(on),
            ..Default::default()
        })
        .map_err(|error| format!("couldn't keep the setting: {error}"))
}

fn new_device_id() -> Result<String, String> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!(
        "dev_{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

/// The server's API, from the address a person types.
fn server_base(raw: &str, development: bool) -> Result<url::Url, String> {
    let wrong = || "that isn't a Misty server's address, such as https://misty.example".to_owned();
    let mut url = realtime::base_of(raw.trim()).map_err(|_| wrong())?;
    if url.query().is_some()
        || url.fragment().is_some()
        || !matches!(url.path().trim_end_matches('/'), "" | "/v1")
    {
        return Err(wrong());
    }
    if url.scheme() != "https" && !(development && is_here(&url)) {
        return Err("the server's address must start with https://".into());
    }
    url.set_path("/v1");
    Ok(url)
}

fn is_here(url: &url::Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(name)) => {
            name == "localhost" || name.ends_with(".localhost") || name == "host.docker.internal"
        }
        Some(url::Host::Ipv4(address)) => address.is_loopback(),
        Some(url::Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

fn check_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MOST_NAME || name.chars().any(char::is_control) {
        return Err(format!("a computer's name has 1 to {MOST_NAME} characters"));
    }
    Ok(name.to_owned())
}

/// Text from elsewhere, safe to print in a terminal.
fn shown(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(200).collect()
}

fn folder_as_typed(raw: &str) -> Result<PathBuf, String> {
    let safe = crate::host::environment::validate_safe_path("folder", raw)?;
    std::path::absolute(Path::new(&safe)).map_err(|error| error.to_string())
}

/// The folder's real path. Misty's own files stay out of reach, so no folder above them counts.
fn project_folder(home: &Path, raw: &str) -> Result<String, String> {
    let typed = folder_as_typed(raw)?;
    let folder = std::fs::canonicalize(&typed)
        .map_err(|error| format!("can't open {}: {error}", typed.display()))?;
    if !folder.is_dir() {
        return Err(format!("{} isn't a folder", folder.display()));
    }
    let own = home.join(".misty");
    let own = std::fs::canonicalize(&own).unwrap_or(own);
    if own.starts_with(&folder) || folder.starts_with(&own) {
        return Err(format!(
            "{} holds Misty's own files; choose a project's folder",
            folder.display()
        ));
    }
    let text = folder.to_str().ok_or("the folder's name must be text")?;
    crate::host::environment::validate_safe_path("folder", text)
}

fn change_folders(
    home: &Path,
    record: &Record,
    change: impl FnOnce(&mut Vec<String>) -> Result<(), String>,
) -> Result<(), String> {
    use crate::host::environment::{
        environment_toml_path_for, parse_environment_toml, save_environment_toml,
        EnvironmentDeviceSection, ParsedEnvironmentConfig, ENVIRONMENT_SCHEMA_VERSION,
    };
    let path = environment_toml_path_for(home);
    let mut config = match std::fs::read_to_string(&path) {
        Ok(raw) => parse_environment_toml(&raw)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => ParsedEnvironmentConfig {
            schema: ENVIRONMENT_SCHEMA_VERSION,
            device: EnvironmentDeviceSection {
                id: record.device_id.clone(),
                name: record.device_name.clone(),
                kind: "local".into(),
            },
            location: Default::default(),
            sandbox: Default::default(),
            requirements: Default::default(),
        },
        Err(error) => return Err(format!("couldn't read {}: {error}", path.display())),
    };
    change(&mut config.sandbox.allowed_folders)?;
    save_environment_toml(&path, &config)
}

fn allow_folder(home: &Path, record: &Record, raw: &str) -> Result<String, String> {
    let folder = project_folder(home, raw)?;
    change_folders(home, record, |folders| {
        if !folders.contains(&folder) {
            folders.push(folder.clone());
        }
        Ok(())
    })?;
    Ok(folder)
}

fn remove_folder(home: &Path, record: &Record, raw: &str) -> Result<String, String> {
    let typed = folder_as_typed(raw)?;
    let real = std::fs::canonicalize(&typed).unwrap_or_else(|_| typed.clone());
    change_folders(home, record, |folders| {
        let before = folders.len();
        folders.retain(|folder| Path::new(folder) != typed && Path::new(folder) != real);
        if folders.len() == before {
            return Err(format!("{} isn't an allowed folder", typed.display()));
        }
        Ok(())
    })?;
    Ok(real.display().to_string())
}

fn allowed_folders(home: &Path) -> Result<Vec<String>, String> {
    let path = crate::host::environment::environment_toml_path_for(home);
    match std::fs::read_to_string(&path) {
        Ok(raw) => Ok(crate::host::environment::parse_environment_toml(&raw)?
            .sandbox
            .allowed_folders),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("couldn't read {}: {error}", path.display())),
    }
}
