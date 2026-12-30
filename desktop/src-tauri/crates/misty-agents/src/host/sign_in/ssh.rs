//! What Misty's app on another computer runs here over SSH, with the owner's own SSH sign-in: it starts the host on a
//! server, and lets the owner choose a project's folder. It needs no Misty account on this computer.
//!
//! Each command prints one line of JSON. Agents can't use them, see `guard`.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use misty_core::protocol::{ClientMessage, HostSettingsPatch, Reply, SessionPaths, StopRuns};
use serde_json::{json, Value};

use super::commands::{ask, computer_name, is_running};
use super::{allow_folder, guard, hold_soon, new_device_id, set_remote_control, Computer, Record};
use crate::host::settings::Settings;

const STARTING: Duration = Duration::from_secs(15);
const MOST_FOLDERS: usize = 1000;

pub(crate) const USAGE: &str =
    "misty-agents host ssh status|start [--restart]|folders [<folder>]|allow <folder> --session <name> --channel <channel>";

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Status,
    Start { restart: bool },
    Folders(Option<String>),
    Allow(String),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Order {
    action: Action,
    session: String,
    channel: String,
}

/// None when the arguments ask for something else.
pub(crate) fn read(args: &[String]) -> Option<Result<Order, String>> {
    (args.first()? == "ssh").then(|| parse(&args[1..]))
}

fn parse(args: &[String]) -> Result<Order, String> {
    let (mut session, mut channel, mut restart) = (None, None, false);
    let mut words = Vec::new();
    let mut rest = args.iter();
    let mut only_words = false;
    while let Some(arg) = rest.next() {
        let mut value = || {
            rest.next()
                .cloned()
                .ok_or_else(|| format!("missing value for {arg}"))
        };
        match arg.as_str() {
            word if only_words || !word.starts_with('-') => words.push(word),
            "--" => only_words = true,
            "--session" => session = Some(value()?),
            "--channel" => channel = Some(value()?),
            "--restart" => restart = true,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let action = match words.as_slice() {
        ["status"] => Action::Status,
        ["start"] => Action::Start { restart },
        ["folders"] => Action::Folders(None),
        ["folders", folder] => Action::Folders(Some((*folder).to_owned())),
        ["allow", folder] => Action::Allow((*folder).to_owned()),
        _ => return Err("ssh takes status, start, folders or allow".into()),
    };
    let session = session.ok_or("missing --session")?;
    let channel = channel.ok_or("missing --channel")?;
    misty_core::protocol::paths::validate_name(&session)?;
    misty_core::protocol::paths::validate_name(&channel)?;
    Ok(Order {
        action,
        session,
        channel,
    })
}

pub(crate) fn run(order: Order) -> i32 {
    match guard::check(true).and_then(|()| carry_out(order)) {
        Ok(answer) => {
            println!("{answer}");
            crate::host::OK
        }
        Err(error) => {
            println!("{}", json!({ "error": error }));
            crate::host::FAILED
        }
    }
}

fn carry_out(order: Order) -> Result<Value, String> {
    let home = misty_core::protocol::paths::misty_root()
        .and_then(|root| root.parent().map(Path::to_path_buf))
        .ok_or("this server has no home folder for Misty's files")?;
    let computer = Computer {
        home,
        channel: order.channel,
        open_vault: Box::new(crate::host::remote::realtime::open_vault),
    };
    let paths = computer.paths(&order.session)?;
    match order.action {
        Action::Status => Ok(status(&paths)),
        Action::Start { restart } => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())?
            .block_on(start(&computer, &paths, restart)),
        Action::Folders(folder) => folders(folder.as_deref().map(Path::new)),
        Action::Allow(folder) => {
            let record = computer.last_record().map_or_else(unsigned, Ok)?;
            Ok(json!({ "path": allow_folder(&computer.home, &record, &folder)? }))
        }
    }
}

/// Names this computer in its own settings when no account did.
fn unsigned() -> Result<Record, String> {
    Ok(Record {
        server: String::new(),
        account: String::new(),
        person: String::new(),
        session: String::new(),
        device_id: new_device_id()?,
        device_name: computer_name(),
        signed_in: false,
    })
}

/// Whether the host that runs is older than its program, as after an update.
fn outdated(paths: &SessionPaths) -> bool {
    let started = crate::host::terminal::persist::io::load_json::<Value>(&paths.info)
        .and_then(|info| info["started_at_ms"].as_u64());
    let changed = std::env::current_exe()
        .and_then(std::fs::metadata)
        .and_then(|program| program.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok());
    matches!((started, changed), (Some(started), Some(changed)) if changed.as_millis() > u128::from(started))
}

fn status(paths: &SessionPaths) -> Value {
    let running = is_running(paths);
    json!({
        "version": super::commands::VERSION,
        "running": running,
        "outdated": running && outdated(paths),
        "open": Settings::load(paths.dir.join("settings.json")).kept().remote_control,
    })
}

async fn start(computer: &Computer, paths: &SessionPaths, restart: bool) -> Result<Value, String> {
    let signed_in = computer
        .record()
        .is_ok_and(|record| record.session == paths.session);
    let open = Settings::load(paths.dir.join("settings.json"))
        .kept()
        .remote_control;
    // The owner may have turned this off here on purpose.
    if signed_in && !open {
        return Err("control from your other devices is off there; run `misty-agents host remote-control on` on that computer".into());
    }
    if is_running(paths) && restart && outdated(paths) {
        crate::host::terminal::session::stop_session(paths, StopRuns::End)?;
        drop(hold_soon(paths).await?);
    }
    if is_running(paths) {
        if !open {
            let patch = HostSettingsPatch {
                remote_control: Some(true),
                ..Default::default()
            };
            match ask(paths, ClientMessage::Settings(patch)).await? {
                Reply::Done => {}
                other => tracing::debug!(?other, "the host kept its settings"),
            }
        }
    } else {
        set_remote_control(paths, true)?;
        let program = std::env::current_exe().map_err(|error| error.to_string())?;
        if !start_service(paths, &program) {
            start_alone(paths, &program)?;
        }
        let deadline = Instant::now() + STARTING;
        while !is_running(paths) {
            if Instant::now() >= deadline {
                return Err("Misty didn't start on that server".into());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    let mut answer = status(paths);
    answer["service"] = json!(has_service(paths));
    Ok(answer)
}

#[cfg(target_os = "linux")]
fn has_service(paths: &SessionPaths) -> bool {
    misty_core::protocol::login_item::unit_path(paths).is_some_and(|path| path.exists())
}

#[cfg(not(target_os = "linux"))]
fn has_service(_paths: &SessionPaths) -> bool {
    false
}

/// A service comes back after a restart. Not every server has one for each person.
#[cfg(target_os = "linux")]
fn start_service(paths: &SessionPaths, program: &Path) -> bool {
    let started = misty_core::protocol::login_item::install(paths, program)
        .and_then(|()| misty_core::protocol::login_item::start(paths));
    if started.is_err() {
        let _ = misty_core::protocol::login_item::uninstall(paths);
    }
    started.is_ok()
}

#[cfg(not(target_os = "linux"))]
fn start_service(_paths: &SessionPaths, _program: &Path) -> bool {
    false
}

#[cfg(unix)]
fn start_alone(paths: &SessionPaths, program: &Path) -> Result<(), String> {
    use std::os::unix::process::CommandExt as _;
    let mut command = std::process::Command::new(program);
    command
        .args([
            "host",
            "--session",
            &paths.session,
            "--channel",
            &paths.channel,
        ])
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: setsid is safe to call between fork and exec. It keeps the host going after the SSH connection ends.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
        .spawn()
        .map(drop)
        .map_err(|error| format!("couldn't start Misty: {error}"))
}

#[cfg(not(unix))]
fn start_alone(_paths: &SessionPaths, _program: &Path) -> Result<(), String> {
    let _ = Stdio::null();
    Err("Misty can't be started over SSH on this system".into())
}

/// The folders in one, for choosing a project. Hidden ones are left out.
fn folders(folder: Option<&Path>) -> Result<Value, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let folder = folder
        .map(Path::to_path_buf)
        .or(home)
        .ok_or("this server has no home folder")?;
    if !folder.is_absolute() {
        return Err("choose a folder by its full path".into());
    }
    let folder = std::fs::canonicalize(&folder)
        .map_err(|error| format!("can't open {}: {error}", folder.display()))?;
    let entries = std::fs::read_dir(&folder)
        .map_err(|error| format!("can't open {}: {error}", folder.display()))?;
    let mut found: Vec<(String, bool)> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            (!name.starts_with('.')).then(|| (name, entry.path().join(".git").exists()))
        })
        .collect();
    found.sort_by_key(|(name, _)| name.to_lowercase());
    let more = found.len() > MOST_FOLDERS;
    found.truncate(MOST_FOLDERS);
    Ok(json!({
        "path": folder.to_string_lossy(),
        "parent": folder.parent().map(|parent| parent.to_string_lossy()),
        "git": folder.join(".git").exists(),
        "folders": found.into_iter().map(|(name, git)| json!({ "name": name, "git": git })).collect::<Vec<_>>(),
        "more": more,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(args: &[&str]) -> Option<Result<Order, String>> {
        read(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn a_folder_with_any_name_is_read_as_one_word() {
        let args = [
            "ssh",
            "allow",
            "--session",
            "a-1",
            "--channel",
            "rel",
            "--",
            "-my site; rm",
        ];
        let read = order(&args).unwrap().unwrap();
        assert_eq!(read.action, Action::Allow("-my site; rm".into()));
        assert_eq!(
            (read.session.as_str(), read.channel.as_str()),
            ("a-1", "rel")
        );
        assert!(
            order(&["ssh", "allow", "--session", "a/b", "--channel", "rel", "/x"])
                .unwrap()
                .is_err()
        );
        assert!(order(&["ssh", "start"]).unwrap().is_err());
        assert!(order(&["start"]).is_none());
    }

    #[test]
    fn folders_are_listed_by_name_with_their_repositories() {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["b/.git", "A", ".hidden"] {
            std::fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        std::fs::write(dir.path().join("file"), "").unwrap();
        let listed = folders(Some(dir.path())).unwrap();
        assert_eq!(
            listed["folders"],
            json!([{ "name": "A", "git": false }, { "name": "b", "git": true }])
        );
        assert!(folders(Some(Path::new("relative"))).is_err());
    }
}
