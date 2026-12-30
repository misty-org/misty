//! What the owner lets a folder's computers have: variables, which stay sealed on this computer, and addresses.
//!
//! A value goes into the computer that runs the project, where the project's own code can read it. It is never shown,
//! synced or written into a log, and it is taken out of everything a command says before an agent or a window gets it.

use std::sync::Arc;

use rusqlite::params;
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

use super::super::{now, text, Caller, RemoteControl};
use super::store::{open, said};

const SERVICE: &str = "misty-build-variables";
const LONGEST_VALUE: usize = 64 * 1024;
const MOST_VARIABLES: usize = 200;
const MOST_HOSTS: usize = 100;
/// Shorter values stand in too many ordinary words to be taken out.
const SHORTEST_HIDDEN: usize = 4;

/// The package registries, the same ones the Bots' installs may reach. Everything else is closed until the owner
/// opens it.
pub(super) const REGISTRIES: &[&str] = &[
    "registry.npmjs.org",
    "registry.yarnpkg.com",
    "crates.io",
    "static.crates.io",
    "index.crates.io",
    "pypi.org",
    "files.pythonhosted.org",
    "proxy.golang.org",
    "sum.golang.org",
    "storage.googleapis.com",
    "rubygems.org",
    "repo.packagist.org",
    "packagist.org",
];

fn sealed_as(account: &str, folder: &str, name: &str) -> String {
    let mut hash = Sha256::new();
    for part in [account, folder, name] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    hex::encode(hash.finalize())
}

fn names(control: &RemoteControl, folder: &str) -> Result<Vec<(String, i64)>, String> {
    let (db, account) = open(control)?;
    let mut found = db
        .prepare(
            "SELECT name, updated_at FROM build_machine_variables WHERE account = ?1 AND folder = ?2 ORDER BY name",
        )
        .map_err(said)?;
    let rows = found
        .query_map(params![account, folder], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .map_err(said)?;
    rows.collect::<Result<_, _>>().map_err(said)
}

/// The addresses the owner opened for a folder.
pub(super) fn opened(control: &RemoteControl, folder: &str) -> Result<Vec<String>, String> {
    use rusqlite::OptionalExtension as _;
    let (db, account) = open(control)?;
    let found: Option<String> = db
        .query_row(
            "SELECT hosts FROM build_machine_hosts WHERE account = ?1 AND folder = ?2",
            params![account, folder],
            |row| row.get(0),
        )
        .optional()
        .map_err(said)?;
    Ok(found
        .and_then(|hosts| serde_json::from_str(&hosts).ok())
        .unwrap_or_default())
}

fn write_hosts(control: &RemoteControl, folder: &str, hosts: &[String]) -> Result<(), String> {
    let (db, account) = open(control)?;
    db.execute(
        "INSERT INTO build_machine_hosts (account, folder, hosts) VALUES (?1, ?2, ?3)
         ON CONFLICT (account, folder) DO UPDATE SET hosts = ?3",
        params![account, folder, serde_json::to_string(hosts).map_err(said)?],
    )
    .map(drop)
    .map_err(said)
}

pub(super) fn open_also(control: &RemoteControl, folder: &str, host: &str) -> Result<(), String> {
    let mut hosts = opened(control, folder)?;
    let host = address(host)?;
    if !hosts.contains(&host) {
        hosts.push(host);
    }
    write_hosts(control, folder, &hosts)
}

/// A public name with or without a port. The door checks each one again when it is used.
pub(super) fn address(raw: &str) -> Result<String, String> {
    let host = raw.trim().trim_end_matches('/').to_ascii_lowercase();
    let host = host
        .strip_prefix("https://")
        .or_else(|| host.strip_prefix("http://"))
        .unwrap_or(&host);
    let (name, port) = match host.split_once(':') {
        Some((name, port)) => (name, Some(port)),
        None => (host, None),
    };
    let plain = name.len() <= 253
        && name.contains('.')
        && name.split('.').all(|part| {
            !part.is_empty() && part.len() <= 63 && !part.starts_with('-') && !part.ends_with('-')
        })
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'));
    // An address in numbers says nothing about who it belongs to.
    let numbers = name
        .rsplit('.')
        .next()
        .is_some_and(|last| last.bytes().all(|byte| byte.is_ascii_digit()));
    let port_fits = port.is_none_or(|port| port.parse::<u16>().is_ok_and(|port| port > 0));
    if !plain || numbers || !port_fits {
        return Err(format!("{raw} isn't an address like api.example.com."));
    }
    #[cfg(unix)]
    if let Some(why) = misty_core::files::sandbox::never_for_bots(name) {
        return Err(super::life::for_chat(&why));
    }
    Ok(host.to_owned())
}

/// Every variable of a folder with its value, for the computer that runs the project and to take out of its output.
pub(super) fn values(
    control: &RemoteControl,
    folder: &str,
) -> Result<Vec<(String, String)>, String> {
    let account = control.account_id();
    names(control, folder)?
        .into_iter()
        .filter_map(|(name, _)| {
            let found = control
                .vault
                .load(SERVICE, &sealed_as(&account, folder, &name));
            match found {
                Ok(Some(value)) => Some(Ok((name, value))),
                Ok(None) => None,
                Err(_) => Some(Err(format!(
                    "The variable {name} couldn't be opened on this computer, so nothing ran."
                ))),
            }
        })
        .collect()
}

pub(super) async fn load(
    control: &Arc<RemoteControl>,
    folder: &str,
) -> Result<Vec<(String, String)>, String> {
    let (control, folder) = (Arc::clone(control), folder.to_owned());
    tokio::task::spawn_blocking(move || values(&control, &folder))
        .await
        .map_err(said)?
}

fn shown(control: &RemoteControl, folder: &str) -> Result<Value, String> {
    let variables: Vec<Value> = names(control, folder)?
        .into_iter()
        .map(|(name, updated_at)| json!({ "name": name, "updated_at": updated_at }))
        .collect();
    Ok(json!({ "variables": variables, "hosts": opened(control, folder)? }))
}

pub(super) fn handle(
    control: &RemoteControl,
    ask: &str,
    asked: &Value,
    caller: &Caller,
) -> Result<Value, String> {
    let folder = super::project_of(control, text(asked, "folder")?, caller)?;
    match ask {
        "set_variable" => {
            caller.only_here()?;
            set(control, &folder, text(asked, "name")?, &asked["value"])?;
        }
        "set_hosts" => {
            // An address is opened by the owner at this computer, or with an answer to its own question.
            caller.only_here()?;
            let hosts = asked["hosts"]
                .as_array()
                .ok_or("Missing hosts.")?
                .iter()
                .map(|host| address(host.as_str().unwrap_or_default()))
                .collect::<Result<Vec<_>, _>>()?;
            if hosts.len() > MOST_HOSTS {
                return Err(format!("A folder can have {MOST_HOSTS} addresses."));
            }
            write_hosts(control, &folder, &hosts)?;
        }
        _ => {}
    }
    shown(control, &folder)
}

fn set(control: &RemoteControl, folder: &str, name: &str, value: &Value) -> Result<(), String> {
    let fits = name.len() <= 100
        && !name.starts_with(|first: char| first.is_ascii_digit())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    if !fits {
        return Err(
            "A name has only letters, digits and _, and doesn't start with a digit.".into(),
        );
    }
    if name.starts_with("MISTY_") || matches!(name, "PATH" | "HOME" | "USER" | "SHELL") {
        return Err(format!("{name} is one the computer sets itself."));
    }
    let (db, account) = open(control)?;
    let sealed = sealed_as(&account, folder, name);
    if value.is_null() {
        control
            .vault
            .delete(SERVICE, &sealed)
            .map_err(|_| "The variable couldn't be removed.".to_owned())?;
        return db
            .execute(
                "DELETE FROM build_machine_variables WHERE account = ?1 AND folder = ?2 AND name = ?3",
                params![account, folder, name],
            )
            .map(drop)
            .map_err(said);
    }
    let value = value.as_str().ok_or("Missing value.")?;
    if value.is_empty() || value.len() > LONGEST_VALUE || value.contains('\0') {
        return Err("A value can't be empty or longer than 64 KB.".into());
    }
    let known = names(control, folder)?;
    if known.len() >= MOST_VARIABLES && !known.iter().any(|(known, _)| known == name) {
        return Err(format!("A folder can have {MOST_VARIABLES} variables."));
    }
    // What the vault answers is never passed on: it could name the value.
    control
        .vault
        .store(SERVICE, &sealed, value)
        .map_err(|_| "The variable couldn't be sealed on this computer.".to_owned())?;
    db.execute(
        "INSERT INTO build_machine_variables (account, folder, name, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (account, folder, name) DO UPDATE SET updated_at = ?4",
        params![account, folder, name, now()],
    )
    .map(drop)
    .map_err(said)
}

/// Takes the values of variables out of what a command says, also when one arrives in two pieces.
#[derive(Default)]
pub(super) struct Hides {
    /// What to look for and what stands there instead, longest first.
    values: Vec<(Vec<u8>, Vec<u8>)>,
    held: Vec<u8>,
}

impl Hides {
    pub(super) fn new(variables: &[(String, String)]) -> Self {
        let mut values: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
        for (name, value) in variables {
            let shown = format!("[{name}]").into_bytes();
            // A value of several lines, such as a key, may be printed line by line.
            let lines = value.lines().map(str::trim).filter(|line| line.len() >= 16);
            for part in std::iter::once(value.trim()).chain(lines) {
                if part.len() >= SHORTEST_HIDDEN {
                    values.push((part.as_bytes().to_vec(), shown.clone()));
                }
            }
        }
        values.sort_by_key(|(value, _)| std::cmp::Reverse(value.len()));
        values.dedup_by(|one, other| one.0 == other.0);
        Self {
            values,
            held: Vec::new(),
        }
    }

    pub(super) fn words(&self, words: &str) -> String {
        let mut once = Self {
            values: self.values.clone(),
            held: Vec::new(),
        };
        String::from_utf8_lossy(&once.push(words.as_bytes(), true)).into_owned()
    }

    /// The next part of a stream. An end that could be the start of a value waits for what follows.
    pub(super) fn push(&mut self, part: &[u8], over: bool) -> Vec<u8> {
        self.held.extend_from_slice(part);
        let bytes = std::mem::take(&mut self.held);
        let mut out = Vec::with_capacity(bytes.len());
        let mut at = 0;
        while at < bytes.len() {
            let rest = &bytes[at..];
            if let Some((value, shown)) = self
                .values
                .iter()
                .find(|(value, _)| rest.starts_with(value))
            {
                out.extend_from_slice(shown);
                at += value.len();
                continue;
            }
            let may_go_on = !over
                && rest.len() >= SHORTEST_HIDDEN
                && self
                    .values
                    .iter()
                    .any(|(value, _)| value.len() > rest.len() && value.starts_with(rest));
            if may_go_on {
                self.held = rest.to_vec();
                break;
            }
            out.push(bytes[at]);
            at += 1;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_taken_out_also_when_it_comes_in_two_pieces() {
        let mut hides = Hides::new(&[("TOKEN".into(), "sk-secret-123".into())]);
        let mut out = hides.push(b"token is sk-secr", false);
        out.extend(hides.push(b"et-123 and more", false));
        out.extend(hides.push(b"", true));
        assert_eq!(String::from_utf8(out).unwrap(), "token is [TOKEN] and more");
        assert_eq!(hides.words("a sk-secret-123b"), "a [TOKEN]b");
    }

    #[test]
    fn only_public_names_are_addresses() {
        assert_eq!(
            address("https://API.example.com/").unwrap(),
            "api.example.com"
        );
        assert_eq!(
            address("db.example.com:5432").unwrap(),
            "db.example.com:5432"
        );
        for raw in [
            "localhost",
            "127.0.0.1",
            "*.example.com",
            "a.com/path",
            "a.com:0",
            "",
        ] {
            assert!(address(raw).is_err(), "{raw}");
        }
    }
}
