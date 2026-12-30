//! A project's setup: the commands in its own `misty.json`, run once in a computer made for that, whose disk is then
//! saved. The project's chats start from it, so none of them installs everything again.
//!
//! The commands are the repository's, so they run only after the owner has read them here, and again after any change.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use rusqlite::{params, OptionalExtension as _};
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

use super::super::{now, text, Caller, RemoteControl};
use super::store::{open, said, Size, TABLES};
use super::variables::{self, Hides};
use super::{life, lock, project_of, tell, tell_folder};
use crate::host::bots::bot_machine::{name_there, InUse, Owner, Plan};

const LONGEST: Duration = Duration::from_secs(60 * 60);
const MOST_LOG: usize = 64 * 1024;
const KEEPS: usize = 5;

/// A saved disk that a new computer starts from.
pub(super) struct Disk {
    pub name: String,
    pub disk_mib: u32,
    pub commands: String,
}

/// The file's name and its commands for Linux, which is what every chat's computer runs.
pub(super) fn commands_of(folder: &str) -> Result<(String, Vec<String>), String> {
    let Some(config) = misty_core::project::repo_scripts::read_config(folder)? else {
        return Ok((String::new(), Vec::new()));
    };
    let words = config
        .scripts_by_os
        .setup
        .as_ref()
        .and_then(|setup| setup.linux.clone().or_else(|| setup.default.clone()));
    let commands = words
        .map(|words| words.trim().to_owned())
        .filter(|words| !words.is_empty())
        .into_iter()
        .collect();
    Ok((config.source_file.unwrap_or_default(), commands))
}

struct Version {
    version: i64,
    created_at: i64,
    bytes: i64,
    commands: String,
    disk: String,
    disk_mib: u32,
    state: String,
    log: String,
    current: bool,
}

fn versions(control: &RemoteControl, folder: &str) -> Result<Vec<Version>, String> {
    let (db, account) = open(control)?;
    let mut found = db
        .prepare(
            "SELECT version, created_at, bytes, commands, disk, disk_mib, state, log, current FROM build_machine_setups
             WHERE account = ?1 AND folder = ?2 ORDER BY version DESC",
        )
        .map_err(said)?;
    let rows = found
        .query_map(params![account, folder], |row| {
            Ok(Version {
                version: row.get(0)?,
                created_at: row.get(1)?,
                bytes: row.get(2)?,
                commands: row.get(3)?,
                disk: row.get(4)?,
                disk_mib: row.get(5)?,
                state: row.get(6)?,
                log: row.get(7)?,
                current: row.get(8)?,
            })
        })
        .map_err(said)?;
    rows.collect::<Result<_, _>>().map_err(said)
}

fn key(commands: &[String]) -> Result<String, String> {
    serde_json::to_string(commands).map_err(said)
}

fn is_approved(control: &RemoteControl, folder: &str, commands: &str) -> Result<bool, String> {
    let (db, account) = open(control)?;
    let known: Option<String> = db
        .query_row(
            "SELECT commands FROM build_machine_approved WHERE account = ?1 AND folder = ?2",
            params![account, folder],
            |row| row.get(0),
        )
        .optional()
        .map_err(said)?;
    Ok(known.is_some_and(|known| known == commands))
}

/// Setups that were under way when the program ended didn't finish.
pub(super) fn cut_off(control: &RemoteControl) -> Result<(), String> {
    control
        .build
        .open(TABLES)?
        .execute(
            "UPDATE build_machine_setups SET state = 'failed', log = log || ?1 WHERE state = 'building'",
            params!["\nMisty closed before the setup was finished.\n"],
        )
        .map(drop)
        .map_err(said)
}

pub(super) fn is_building(control: &RemoteControl, folder: &str) -> bool {
    lock(&control.build.machines.building).contains_key(&(control.account_id(), folder.to_owned()))
}

fn info(control: &RemoteControl, folder: &str) -> Result<Value, String> {
    let (file, commands) = commands_of(folder)?;
    let wanted = key(&commands)?;
    let versions: Vec<Value> = versions(control, folder)?
        .into_iter()
        .map(|one| {
            json!({
                "version": one.version, "created_at": one.created_at, "bytes": one.bytes,
                "outdated": one.commands != wanted, "current": one.current, "state": one.state,
                "log": one.log,
            })
        })
        .collect();
    Ok(json!({
        "file": file,
        "approved": !commands.is_empty() && is_approved(control, folder, &wanted)?,
        "commands": commands,
        "versions": versions,
    }))
}

pub(super) async fn handle(
    control: &Arc<RemoteControl>,
    ask: &str,
    asked: &Value,
    caller: &Caller,
) -> Result<Value, String> {
    let folder = project_of(control, text(asked, "folder")?, caller)?;
    match ask {
        "approve_setup" => {
            caller.only_here()?;
            let shown: Vec<String> = asked["commands"]
                .as_array()
                .ok_or("Missing commands.")?
                .iter()
                .filter_map(|command| command.as_str().map(str::to_owned))
                .collect();
            let (_, commands) = commands_of(&folder)?;
            if commands.is_empty() {
                return Err("This project has no setup commands.".into());
            }
            if shown != commands {
                return Err("The setup file has changed. Read its commands again first.".into());
            }
            let wanted = key(&commands)?;
            {
                let (db, account) = open(control)?;
                db.execute(
                    "INSERT INTO build_machine_approved (account, folder, commands, at) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT (account, folder) DO UPDATE SET commands = ?3, at = ?4",
                    params![account, folder, wanted, now()],
                )
                .map_err(said)?;
            }
            let made = versions(control, &folder)?
                .iter()
                .any(|one| one.commands == wanted && one.state == "ready");
            if !made {
                build(control, &folder, commands)?;
            }
        }
        "rebuild_setup" => {
            let (_, commands) = commands_of(&folder)?;
            if commands.is_empty() {
                return Err("This project has no setup commands.".into());
            }
            if !is_approved(control, &folder, &key(&commands)?)? {
                return Err("The setup commands haven't been allowed on this computer yet. Read them there first.".into());
            }
            build(control, &folder, commands)?;
        }
        "restore_setup" => {
            let version = asked["version"].as_i64().ok_or("Missing version.")?;
            let ready = versions(control, &folder)?
                .iter()
                .any(|one| one.version == version && one.state == "ready");
            if !ready {
                return Err("This version isn't there any more.".into());
            }
            make_current(control, &folder, version)?;
            tell_folder(control, &folder);
        }
        _ => {}
    }
    info(control, &folder)
}

fn make_current(control: &RemoteControl, folder: &str, version: i64) -> Result<(), String> {
    let (db, account) = open(control)?;
    db.execute(
        "UPDATE build_machine_setups SET current = (version = ?3) WHERE account = ?1 AND folder = ?2",
        params![account, folder, version],
    )
    .map(drop)
    .map_err(said)
}

/// Marks that a chat waits for its project's setup, as long as it does.
struct Waits<'a> {
    control: &'a Arc<RemoteControl>,
    conversation: &'a str,
}

impl<'a> Waits<'a> {
    fn new(control: &'a Arc<RemoteControl>, conversation: &'a str) -> Self {
        let waits = Self {
            control,
            conversation,
        };
        waits.set(true);
        waits
    }

    fn set(&self, waits: bool) {
        lock(&self.control.build.machines.chat(self.conversation).now).waits_for_setup = waits;
        tell(self.control, self.conversation);
    }
}

impl Drop for Waits<'_> {
    fn drop(&mut self) {
        self.set(false);
    }
}

/// What a chat's new computer starts from, and what its agent should know about it. A setup that runs right now is
/// waited for. The agent can read the project's files meanwhile.
pub(super) async fn disk_for(
    control: &Arc<RemoteControl>,
    conversation: &str,
    folder: &str,
) -> Result<(Option<Disk>, String), String> {
    let (file, commands) = commands_of(folder)?;
    if commands.is_empty() {
        return Ok((None, String::new()));
    }
    let wanted = key(&commands)?;
    let approved = is_approved(control, folder, &wanted)?;
    let current = |all: Vec<Version>| {
        all.into_iter()
            .find(|one| one.current && one.state == "ready")
            .map(|one| Disk {
                name: one.disk,
                disk_mib: one.disk_mib,
                commands: one.commands,
            })
    };
    let all = versions(control, folder)?;
    let tried = all.iter().any(|one| one.commands == wanted);
    if let Some(disk) = current(all) {
        if disk.commands == wanted {
            return Ok((Some(disk), String::new()));
        }
        // The older one is good enough to begin with. A version that was brought back on purpose stays.
        if approved && !tried {
            build(control, folder, commands)?;
        }
        return Ok((
            Some(disk),
            format!(
                "\nThis computer started from an older setup than the one {file} asks for now.\n"
            ),
        ));
    }
    if !approved {
        return Ok((
            None,
            format!("\nThe setup in {file} hasn't run, because its owner hasn't allowed its commands on this computer yet. Tools the project needs may be missing.\n"),
        ));
    }
    if is_building(control, folder) || !tried {
        let _waits = Waits::new(control, conversation);
        let mut done = build(control, folder, commands)?;
        // It also ends when the one who builds is gone.
        let _ = done.wait_for(|done| *done).await;
        if let Some(disk) = current(versions(control, folder)?) {
            return Ok((Some(disk), String::new()));
        }
    }
    Ok((
        None,
        format!("\nThe setup in {file} failed, so tools the project needs may be missing. Its log is in the chat's computer settings.\n"),
    ))
}

/// Starts the setup, or joins the one that runs already.
fn build(
    control: &Arc<RemoteControl>,
    folder: &str,
    commands: Vec<String>,
) -> Result<tokio::sync::watch::Receiver<bool>, String> {
    let (db, account) = open(control)?;
    let key_here = (account.clone(), folder.to_owned());
    let mut building = lock(&control.build.machines.building);
    if let Some(known) = building.get(&key_here) {
        return Ok(known.clone());
    }
    let last: i64 = db
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM build_machine_setups WHERE account = ?1 AND folder = ?2",
            params![account, folder],
            |row| row.get(0),
        )
        .map_err(said)?;
    let version = last + 1;
    let mut hash = Sha256::new();
    for part in [account.as_str(), folder] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    let disk = format!("disk-{}-{version}", &hex::encode(hash.finalize())[..16]);
    db.execute(
        "INSERT INTO build_machine_setups (account, folder, version, created_at, commands, disk, disk_mib, state)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'building')",
        params![
            account,
            folder,
            version,
            now(),
            key(&commands)?,
            disk,
            Size::USUAL.room().disk_mib
        ],
    )
    .map_err(said)?;
    let (tells, done) = tokio::sync::watch::channel(false);
    building.insert(key_here.clone(), done.clone());
    drop(building);
    tell_folder(control, folder);
    let (this, folder) = (Arc::clone(control), folder.to_owned());
    control.runtime.spawn(async move {
        let owner = Owner::Setup {
            account,
            folder: folder.clone(),
        };
        let made = make(&this, &owner, &folder, version, &disk, &commands).await;
        if let Err(why) = made {
            if let Err(why) = add_log(&this, &folder, version, &format!("\n{why}\n"), true) {
                tracing::warn!(%why, "the end of a setup couldn't be written down");
            }
        }
        // The computer it ran in was only for this.
        if let Err(why) = this.machines().erase(&owner, true).await {
            tracing::warn!(%why, "the computer of a setup couldn't be removed");
        }
        lock(&this.build.machines.building).remove(&key_here);
        tells.send_replace(true);
        tell_folder(&this, &folder);
    });
    Ok(done)
}

/// Adds to what the owner can read about a setup. Only its newest part is kept.
fn add_log(
    control: &RemoteControl,
    folder: &str,
    version: i64,
    words: &str,
    failed: bool,
) -> Result<(), String> {
    let (db, account) = open(control)?;
    let before: String = db
        .query_row(
            "SELECT log FROM build_machine_setups WHERE account = ?1 AND folder = ?2 AND version = ?3",
            params![account, folder, version],
            |row| row.get(0),
        )
        .map_err(said)?;
    let mut log = before + words;
    if log.len() > MOST_LOG {
        let mut from = log.len() - MOST_LOG;
        while !log.is_char_boundary(from) {
            from += 1;
        }
        log.drain(..from);
    }
    db.execute(
        "UPDATE build_machine_setups SET log = ?4, state = CASE WHEN ?5 THEN 'failed' ELSE state END
         WHERE account = ?1 AND folder = ?2 AND version = ?3",
        params![account, folder, version, log, failed],
    )
    .map(drop)
    .map_err(said)
}

async fn make(
    control: &Arc<RemoteControl>,
    owner: &Owner,
    folder: &str,
    version: i64,
    disk: &str,
    commands: &[String],
) -> Result<(), String> {
    let machines = Arc::clone(control.machines());
    let failed = |why: crate::host::bots::bot_machine::Trouble| life::for_chat(&why.message);
    let root = PathBuf::from(folder);
    // One that was left from a setup that was cut off isn't a clean start.
    machines.erase(owner, true).await.map_err(failed)?;
    let room = Size::USUAL.room();
    machines.plan(
        owner,
        Plan {
            room,
            from: None,
            from_disk_mib: 0,
            names: std::iter::once((root.clone(), name_there(Path::new(folder)))).collect(),
        },
    );
    let env = variables::load(control, folder).await?;
    let mut hosts: Vec<String> = variables::REGISTRIES
        .iter()
        .map(|host| (*host).to_owned())
        .collect();
    hosts.extend(variables::opened(control, folder)?);
    let used = machines.using(owner, &hosts).await.map_err(failed)?;
    used.push(&root, &[]).await.map_err(failed)?;
    let there = used.path_there(&root).map_err(failed)?;
    let until = Instant::now() + LONGEST;
    for command in commands {
        runs(
            control, &used, folder, version, &there, command, &env, until,
        )
        .await?;
    }
    // The chats bring their own files. What the setup installed stays.
    used.ask("clear", json!({ "to": [there] }), Duration::from_secs(300))
        .await
        .map_err(failed)?;
    drop(used);
    let bytes = machines.save_disk(owner, disk).await.map_err(failed)?;
    {
        let (db, account) = open(control)?;
        db.execute(
            "UPDATE build_machine_setups SET state = 'ready', bytes = ?4, disk_mib = ?5
             WHERE account = ?1 AND folder = ?2 AND version = ?3",
            params![
                account,
                folder,
                version,
                i64::try_from(bytes).unwrap_or(i64::MAX),
                room.disk_mib
            ],
        )
        .map_err(said)?;
    }
    make_current(control, folder, version)?;
    forget_old(control, folder).await;
    Ok(())
}

#[allow(
    clippy::too_many_arguments,
    reason = "one command of one setup, with all it needs"
)]
async fn runs(
    control: &Arc<RemoteControl>,
    used: &InUse,
    folder: &str,
    version: i64,
    there: &str,
    command: &str,
    env: &[(String, String)],
    until: Instant,
) -> Result<(), String> {
    let failed = |why: crate::host::bots::bot_machine::Trouble| life::for_chat(&why.message);
    let mut hides = Hides::new(env);
    let run = crate::host::remote::remote_control::random_id("run_");
    let with = json!({
        "run": run, "argv": ["/bin/bash", "-c", command], "dir": there, "env": env,
    });
    used.ask("spawn", with, Duration::from_secs(60))
        .await
        .map_err(failed)?;
    let mut offset = 0;
    loop {
        if Instant::now() > until {
            let kill = json!({ "run": run });
            let _ = used.ask("kill", kill, Duration::from_secs(20)).await;
            return Err("The setup took longer than an hour and was stopped.".into());
        }
        let with = json!({ "run": run, "offset": offset, "wait_ms": 5000 });
        let part = used
            .ask("read", with, Duration::from_secs(40))
            .await
            .map_err(failed)?;
        let bytes = STANDARD
            .decode(part["data"].as_str().unwrap_or_default())
            .unwrap_or_default();
        offset = part["next"].as_u64().unwrap_or(offset);
        let ended = part["ended"] == json!(true);
        let words = hides.push(&bytes, ended);
        if !words.is_empty() {
            add_log(
                control,
                folder,
                version,
                &String::from_utf8_lossy(&words),
                false,
            )?;
            tell_folder(control, folder);
        }
        if ended {
            return match part["code"].as_i64() {
                Some(0) => Ok(()),
                Some(code) => Err(format!("The setup ended with an error ({code}).")),
                None => Err(format!(
                    "The setup didn't run: {}",
                    part["why"].as_str().unwrap_or("it was stopped")
                )),
            };
        }
    }
}

/// Keeps the newest versions and the one in use.
async fn forget_old(control: &Arc<RemoteControl>, folder: &str) {
    let all = versions(control, folder).unwrap_or_default();
    let old: Vec<(i64, String)> = all
        .into_iter()
        .filter(|one| one.state != "building")
        .skip(KEEPS)
        .filter(|one| !one.current)
        .map(|one| (one.version, one.disk))
        .collect();
    for (version, disk) in old {
        let with = json!({ "disk": disk });
        let gone = control
            .machines()
            .ask_helper("unsave", with, Duration::from_secs(120))
            .await;
        if let Err(why) = gone {
            tracing::warn!(%why, "an old setup's disk couldn't be removed");
            continue;
        }
        let forgot = open(control).and_then(|(db, account)| {
            db.execute(
                "DELETE FROM build_machine_setups WHERE account = ?1 AND folder = ?2 AND version = ?3",
                params![account, folder, version],
            )
            .map_err(said)
        });
        if let Err(why) = forgot {
            tracing::warn!(%why, "an old setup couldn't be forgotten");
        }
    }
}
