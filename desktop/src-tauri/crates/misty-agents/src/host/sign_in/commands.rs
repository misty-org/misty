use misty_core::protocol::{
    ClientKind, ClientMessage, HostClient, HostSessionRequest, HostSettingsPatch, Reply,
    SessionPaths,
};

use super::{
    allow_folder, allowed_folders, check_name, guard, remove_folder, server_base,
    set_remote_control, shown, Computer, OwnerSession,
};
use crate::host::settings::Settings;

pub(crate) const USAGE: &str = "misty-agents host sign-in|login --server <address> [--name <name>], or host sign-out|status|start|ensure|stop|run|doctor|logs|link-phone, host remote-control on|off, host folder allow|remove <folder>, host trust, host data init|migrate|recover|cleanup <path>; each also takes --channel <channel> and --without-terminal";

pub(super) const VERSION: &str = env!("CARGO_PKG_VERSION");
const STARTING: std::time::Duration = std::time::Duration::from_secs(10);

#[derive(Debug, PartialEq, Eq)]
enum Action {
    SignIn {
        server: String,
        name: Option<String>,
    },
    SignOut,
    Status,
    RemoteControl(bool),
    AllowFolder(String),
    RemoveFolder(String),
    Trust,
    Start,
    Ensure,
    Stop,
    Run,
    Doctor(Vec<String>),
    Logs(Vec<String>),
    LinkPhone(Vec<String>),
    Data(Vec<String>),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Order {
    action: Action,
    channel: String,
    without_terminal: bool,
}

/// None when the arguments name a host by its session, as Misty's app does.
pub(crate) fn read(args: &[String]) -> Option<Result<Order, String>> {
    let ours = match args.first()?.as_str() {
        "sign-in" | "login" | "sign-out" | "remote-control" | "folder" | "trust" | "start"
        | "ensure" | "doctor" | "logs" | "link-phone" | "data" | "run" => true,
        "status" | "stop" => !args.iter().any(|arg| arg == "--session"),
        _ => false,
    };
    ours.then(|| parse(args))
}

fn parse(args: &[String]) -> Result<Order, String> {
    if matches!(
        args.first().map(String::as_str),
        Some("doctor" | "logs" | "link-phone" | "data")
    ) {
        let rest = args[1..].to_vec();
        let action = match args[0].as_str() {
            "doctor" => Action::Doctor(rest),
            "logs" => Action::Logs(rest),
            "link-phone" => Action::LinkPhone(rest),
            _ => Action::Data(rest),
        };
        return Ok(Order {
            action,
            channel: misty_core::protocol::paths::channel(!cfg!(debug_assertions), "default"),
            without_terminal: true,
        });
    }
    let mut server = None;
    let mut name = None;
    let mut channel = None;
    let mut without_terminal = false;
    let mut words = Vec::new();
    let signing_in = matches!(args[0].as_str(), "sign-in" | "login");
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || {
            rest.next()
                .cloned()
                .ok_or_else(|| format!("missing value for {arg}"))
        };
        match arg.as_str() {
            "--server" if signing_in => server = Some(value()?),
            "--name" if signing_in => name = Some(value()?),
            "--channel" => channel = Some(value()?),
            "--without-terminal" => without_terminal = true,
            word if !word.starts_with('-') => words.push(word),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let action = match words.as_slice() {
        ["sign-in"] | ["login"] => Action::SignIn {
            server: server.ok_or("missing --server")?,
            name,
        },
        ["sign-out"] => Action::SignOut,
        ["status"] => Action::Status,
        ["trust"] => Action::Trust,
        ["start"] => Action::Start,
        ["ensure"] => Action::Ensure,
        ["stop"] => Action::Stop,
        ["run"] => Action::Run,
        ["remote-control", "on"] => Action::RemoteControl(true),
        ["remote-control", "off"] => Action::RemoteControl(false),
        ["remote-control", ..] => return Err("remote-control takes on or off".into()),
        ["folder", "allow", folder] => Action::AllowFolder((*folder).to_owned()),
        ["folder", "remove", folder] => Action::RemoveFolder((*folder).to_owned()),
        ["folder", ..] => return Err("folder takes allow or remove, and one folder".into()),
        _ => return Err("too many arguments".into()),
    };
    let channel = channel.unwrap_or_else(|| {
        misty_core::protocol::paths::channel(!cfg!(debug_assertions), "default")
    });
    misty_core::protocol::paths::validate_name(&channel)
        .map_err(|error| error.replacen("session", "channel", 1))?;
    Ok(Order {
        action,
        channel,
        without_terminal,
    })
}

pub(crate) fn run(order: Order) -> i32 {
    match guard::check(order.without_terminal).and_then(|()| carry_out(order)) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("misty-agents host: {}", shown(&error));
            crate::host::FAILED
        }
    }
}

fn carry_out(order: Order) -> Result<i32, String> {
    let home = misty_core::protocol::paths::misty_root()
        .and_then(|root| root.parent().map(std::path::Path::to_path_buf))
        .ok_or("no home folder to keep the host's files in")?;
    let computer = Computer {
        home,
        channel: order.channel,
        open_vault: Box::new(crate::host::remote::realtime::open_vault),
    };
    if order.action == Action::Run {
        return serve(&computer);
    }
    match order.action {
        Action::Doctor(rest) => return Ok(crate::host::cli_tools::run_host_doctor(&rest)),
        Action::Logs(rest) => return Ok(crate::host::cli_tools::run_host_logs(&rest)),
        Action::LinkPhone(rest) => return Ok(crate::host::cli_tools::run_link_phone(&rest)),
        Action::Data(rest) => return Ok(crate::host::cli_tools::run_data_cmd(&rest)),
        _ => {}
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    runtime.block_on(async {
        match order.action {
            Action::SignIn { server, name } => sign_in(&computer, &server, name).await?,
            Action::SignOut => sign_out(&computer).await?,
            Action::Status => return status(&computer).await,
            Action::RemoteControl(on) => remote_control(&computer, on).await?,
            Action::Trust => trust(&computer).await?,
            Action::Start => start(&computer, false).await?,
            Action::Ensure => start(&computer, true).await?,
            Action::Stop => stop(&computer)?,
            Action::AllowFolder(folder) => {
                let folder = allow_folder(&computer.home, &computer.record()?, &folder)?;
                println!("Agents may work in {} on this computer.", shown(&folder));
            }
            Action::RemoveFolder(folder) => {
                let folder = remove_folder(&computer.home, &computer.record()?, &folder)?;
                println!("Removed {}.", shown(&folder));
            }
            Action::Run
            | Action::Doctor(_)
            | Action::Logs(_)
            | Action::LinkPhone(_)
            | Action::Data(_) => {}
        }
        Ok(crate::host::OK)
    })
}

async fn sign_in(computer: &Computer, server: &str, name: Option<String>) -> Result<(), String> {
    let base = server_base(server, cfg!(debug_assertions))?;
    let name = check_name(&name.unwrap_or_else(computer_name))?;
    let record = computer
        .sign_in(
            base,
            &name,
            |started| {
                println!(
                    "On a computer where you use Misty, open Settings, Connections, Enter code."
                );
                println!("On your phone, open Settings, Security, Sign in another device.");
                println!("There, type");
                println!("\n  {}\n", shown(&started.code));
                if !started.link.is_empty() {
                    println!("or open {} there.", shown(&started.link));
                }
                println!("Approve it only if Misty shows \"{name}\". Waiting for your answer.");
            },
            |code| {
                println!("\nNow Misty there asks to confirm this computer. Type");
                println!("\n  {}\n", shown(code));
                println!("Waiting for your answer.");
            },
        )
        .await?;
    println!(
        "Signed in to {} as {}. This computer is \"{}\".",
        shown(&record.server),
        shown(&record.person),
        shown(&record.device_name)
    );
    println!("Control from your other devices is off.");
    // The computer is signed in either way, and `host trust` asks again.
    if let Err(error) = let_control(computer, &record, true).await {
        println!("{}. {TRUST_LATER}", shown(&error));
    }
    let folders = allowed_folders(&computer.home)?;
    if !folders.is_empty() {
        println!("Agents may already work in these folders. Remove any that this account shouldn't have:");
        for folder in folders {
            println!("  {}", shown(&folder));
        }
    }
    println!(
        "Next: misty-agents host folder allow <folder>, host remote-control on, host {}.",
        if cfg!(target_os = "linux") {
            "start"
        } else {
            "run"
        }
    );
    Ok(())
}

const TRUST_LATER: &str =
    "To let one of your devices control this computer, run `misty-agents host trust` here.";

/// Asks about each device that this computer doesn't know. Only a person who sees both screens can
/// tell that the server names the right keys, so nothing but a terminal can answer.
async fn let_control(
    computer: &Computer,
    record: &super::Record,
    only_who_confirmed: bool,
) -> Result<(), String> {
    use std::io::{BufRead as _, IsTerminal as _, Write as _};
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        println!("{TRUST_LATER}");
        return Ok(());
    }
    let (trust, found) = computer.strangers(record).await?;
    let found: Vec<_> = found
        .into_iter()
        .filter(|device| device.confirmed_us || !only_who_confirmed)
        .collect();
    if found.is_empty() && !only_who_confirmed {
        println!("There is no other device to ask about.");
    }
    for device in found {
        let name = shown(&device.name);
        println!("\nMay \"{name}\" control this computer? It has this check code:");
        println!("\n  {}\n", device.check_code());
        println!("Misty shows a device's check code on it, in Settings under Security.");
        print!("Type yes if \"{name}\" shows the same code: ");
        std::io::stdout()
            .flush()
            .map_err(|error| error.to_string())?;
        let mut answer = String::new();
        std::io::stdin()
            .lock()
            .read_line(&mut answer)
            .map_err(|error| error.to_string())?;
        if answer.trim().eq_ignore_ascii_case("yes") {
            trust
                .trust_confirmed_device(
                    device.id,
                    device.user_present_jkt,
                    device.background_jkt,
                    record.device_id.clone(),
                )
                .map_err(|error| error.to_string())?;
            println!("\"{name}\" may control this computer once control from other devices is on.");
        } else {
            println!("\"{name}\" can't control this computer. {TRUST_LATER}");
        }
    }
    Ok(())
}

async fn trust(computer: &Computer) -> Result<(), String> {
    use std::io::IsTerminal as _;
    if !std::io::stdin().is_terminal() {
        return Err("only a person at a terminal can compare check codes".into());
    }
    let record = computer.record()?;
    let paths = computer.paths(&record.session)?;
    let _held = crate::host::server::try_hold(&paths)
        .map_err(|error| error.to_string())?
        .ok_or("Misty is running on this computer; run `misty-agents host stop` first")?;
    let_control(computer, &record, false).await
}

async fn sign_out(computer: &Computer) -> Result<(), String> {
    let record = computer.record()?;
    let confirmed = computer.sign_out().await?;
    background::remove(&computer.paths(&record.session)?)?;
    if confirmed {
        println!("Signed out.");
    } else {
        println!("Removed the sign-in from this computer, but the server didn't confirm it.");
        println!("If this computer still shows in Misty under Settings, Profile, Sessions, sign it out there.");
    }
    Ok(())
}

pub(super) async fn ask(paths: &SessionPaths, body: ClientMessage) -> Result<Reply, String> {
    let client = HostClient::connect(&paths.client_socket, VERSION, ClientKind::App)
        .await
        .map_err(|error| error.to_string())?;
    client
        .request(body)
        .await
        .map_err(|error| error.to_string())
}

pub(super) fn is_running(paths: &SessionPaths) -> bool {
    crate::host::terminal::session::session_info(paths).running
}

async fn status(computer: &Computer) -> Result<i32, String> {
    let record = computer.record()?;
    let paths = computer.paths(&record.session)?;
    println!("Server: {}", shown(&record.server));
    println!("Account: {}", shown(&record.person));
    println!("Computer: {}", shown(&record.device_name));
    let running = is_running(&paths);
    let (state, remote) = if running {
        let session = ask(
            &paths,
            ClientMessage::HostSession(HostSessionRequest::Status),
        )
        .await?;
        let state = match session {
            Reply::Session(state) if state.connected => "running, connected",
            Reply::Session(state) if state.signed_in => "running, not connected",
            _ => "running, but the server signed it out",
        };
        let remote = matches!(
            ask(&paths, ClientMessage::RemoteControlGet).await?,
            Reply::RemoteControl(true)
        );
        (state, remote)
    } else {
        let kept = Settings::load(paths.dir.join("settings.json")).kept();
        let state = if signed_in(computer, &record.session, &paths)? {
            "not running"
        } else {
            "not running, because the server signed it out"
        };
        (state, kept.remote_control)
    };
    println!("Host: {state}");
    println!(
        "Control from your other devices: {}",
        if remote { "on" } else { "off" }
    );
    let folders = allowed_folders(&computer.home)?;
    if folders.is_empty() {
        println!("Allowed folders: none");
    } else {
        println!("Allowed folders:");
        for folder in folders {
            println!("  {}", shown(&folder));
        }
    }
    Ok(if running {
        crate::host::OK
    } else {
        crate::host::FAILED
    })
}

async fn remote_control(computer: &Computer, on: bool) -> Result<(), String> {
    let record = computer.record()?;
    let paths = computer.paths(&record.session)?;
    if is_running(&paths) {
        let patch = HostSettingsPatch {
            remote_control: Some(on),
            ..Default::default()
        };
        ask(&paths, ClientMessage::Settings(patch)).await?;
    } else {
        let _held = crate::host::server::try_hold(&paths)
            .map_err(|error| error.to_string())?
            .ok_or("Misty is starting or stopping on this computer; try again")?;
        set_remote_control(&paths, on)?;
    }
    println!(
        "Control from your other devices is {}.",
        if on { "on" } else { "off" }
    );
    if on {
        println!("Your account also needs two-factor sign-in for it.");
    }
    Ok(())
}

/// Whether the sign-in is still kept here. The host drops it when the server ends it.
fn signed_in(computer: &Computer, session: &str, paths: &SessionPaths) -> Result<bool, String> {
    let vault = (computer.open_vault)(paths)?;
    Ok(OwnerSession::load(&vault, session)?.is_some())
}

const SIGNED_OUT: &str =
    "this computer was signed out; run `misty-agents host sign-out`, then sign in again";

async fn start(computer: &Computer, ensure_linger: bool) -> Result<(), String> {
    let record = computer.record()?;
    let paths = computer.paths(&record.session)?;
    if is_running(&paths) {
        println!(
            "Misty is already running on this computer as \"{}\".",
            shown(&record.device_name)
        );
        if ensure_linger {
            enable_linux_linger();
        } else if !background::installed(&paths) {
            println!(
                "To start it with the computer, run `misty-agents host stop`, then this again."
            );
        }
        return Ok(());
    }
    if !signed_in(computer, &record.session, &paths)? {
        return Err(SIGNED_OUT.into());
    }
    background::start(&paths)?;
    let deadline = std::time::Instant::now() + STARTING;
    while !is_running(&paths) {
        if std::time::Instant::now() >= deadline {
            return Err("Misty didn't start; run `misty-agents host run` to see why".into());
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    println!(
        "Misty is running on this computer as \"{}\", and starts again when you sign in here.",
        shown(&record.device_name)
    );
    if ensure_linger {
        enable_linux_linger();
    } else {
        println!("To keep it running while you're signed out of this computer, run `loginctl enable-linger`.");
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn enable_linux_linger() {
    let user = std::env::var("USER").unwrap_or_default();
    if user.is_empty() {
        return;
    }
    let already = std::process::Command::new("loginctl")
        .args(["show-user", &user, "-p", "Linger", "--value"])
        .output()
        .ok()
        .is_some_and(|out| {
            out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "yes"
        });
    if already {
        println!("Systemd linger is already enabled for {user}.");
        return;
    }
    let enabled = std::process::Command::new("loginctl")
        .args(["enable-linger", &user])
        .output()
        .ok()
        .is_some_and(|out| out.status.success());
    if enabled {
        println!("Enabled systemd linger for {user} so Misty stays online after logout.");
    } else {
        println!(
            "Could not enable linger automatically. Run `sudo loginctl enable-linger {user}` to keep Misty running after logout."
        );
    }
}

#[cfg(not(target_os = "linux"))]
fn enable_linux_linger() {}

fn stop(computer: &Computer) -> Result<(), String> {
    let record = computer.record()?;
    let paths = computer.paths(&record.session)?;
    if is_running(&paths) {
        crate::host::terminal::session::stop_session(&paths, misty_core::protocol::StopRuns::End)?;
    }
    background::remove(&paths)?;
    println!("Misty isn't running on this computer. It stays signed in.");
    Ok(())
}

/// The host as a service that starts with the owner's session on this computer.
#[cfg(target_os = "linux")]
mod background {
    use misty_core::protocol::{login_item, SessionPaths};

    pub(super) fn installed(paths: &SessionPaths) -> bool {
        login_item::unit_path(paths).is_some_and(|path| path.exists())
    }

    pub(super) fn start(paths: &SessionPaths) -> Result<(), String> {
        let program = std::env::current_exe().map_err(|error| error.to_string())?;
        // Not the app's arguments: this way the host keeps its approved name, and never starts signed out.
        let args = [
            "host",
            "run",
            "--channel",
            &paths.channel,
            "--without-terminal",
        ];
        login_item::install_with(paths, &program, &args.map(str::to_owned))
            .and_then(|()| login_item::start(paths))
            .map_err(|error| {
                let _ = login_item::uninstall(paths);
                format!("{error}. `misty-agents host run` works without it")
            })
    }

    pub(super) fn remove(paths: &SessionPaths) -> Result<(), String> {
        if !installed(paths) {
            return Ok(());
        }
        login_item::uninstall(paths)
            .map_err(|error| format!("couldn't remove Misty's service: {error}"))
    }
}

/// Elsewhere the desktop app looks after the host.
#[cfg(not(target_os = "linux"))]
mod background {
    use misty_core::protocol::SessionPaths;

    pub(super) fn installed(_paths: &SessionPaths) -> bool {
        false
    }

    pub(super) fn start(_paths: &SessionPaths) -> Result<(), String> {
        Err("this works on Linux only; use `misty-agents host run`, or Misty's app".into())
    }

    pub(super) fn remove(_paths: &SessionPaths) -> Result<(), String> {
        Ok(())
    }
}

fn serve(computer: &Computer) -> Result<i32, String> {
    let record = computer.record()?;
    let paths = computer.paths(&record.session)?;
    if is_running(&paths) {
        println!("Misty is already running on this computer.");
        return Ok(crate::host::OK);
    }
    if !signed_in(computer, &record.session, &paths)? {
        eprintln!("misty-agents host: {SIGNED_OUT}");
        return Ok(crate::host::SIGNED_OUT);
    }
    // The host tells the server its name from here, so it keeps the one the owner approved.
    std::env::set_var("COMPUTERNAME", &record.device_name);
    println!(
        "Misty is running on this computer as \"{}\". Press Control-C to stop.",
        shown(&record.device_name)
    );
    Ok(crate::host::serve(paths))
}

pub(super) fn computer_name() -> String {
    let named: String = system_name()
        .unwrap_or_default()
        .trim()
        .trim_end_matches(".local")
        .chars()
        .filter(|c| !c.is_control())
        .take(super::MOST_NAME)
        .collect();
    if named.trim().is_empty() {
        "This computer".into()
    } else {
        named
    }
}

#[cfg(target_os = "macos")]
fn system_name() -> Option<String> {
    std::process::Command::new("/usr/sbin/scutil")
        .args(["--get", "ComputerName"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn wsl_distro_name() -> Option<String> {
    if let Ok(distro) = std::env::var("WSL_DISTRO_NAME") {
        let trimmed = distro.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    let version = std::fs::read_to_string("/proc/version").ok()?;
    let lower = version.to_ascii_lowercase();
    if lower.contains("microsoft") || lower.contains("wsl") {
        Some("WSL".to_owned())
    } else {
        None
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn system_name() -> Option<String> {
    let mut buffer = [0_u8; 256];
    // SAFETY: gethostname writes at most the length given. The last byte stays zero.
    let failed = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len() - 1) };
    let name = std::ffi::CStr::from_bytes_until_nul(&buffer).ok()?;
    if failed != 0 {
        return None;
    }
    let host = name.to_string_lossy().into_owned();
    if let Some(distro) = wsl_distro_name() {
        Some(format!("{host} (WSL: {distro})"))
    } else {
        Some(host)
    }
}

#[cfg(windows)]
fn system_name() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(line: &str) -> Option<Result<Order, String>> {
        let args: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        read(&args)
    }

    fn action(line: &str) -> Action {
        order(line).unwrap().unwrap().action
    }

    #[test]
    fn the_owners_commands_are_read() {
        assert_eq!(
            order("sign-in --server https://misty.example --name box --channel rel --without-terminal"),
            Some(Ok(Order {
                action: Action::SignIn {
                    server: "https://misty.example".into(),
                    name: Some("box".into())
                },
                channel: "rel".into(),
                without_terminal: true,
            }))
        );
        assert_eq!(action("sign-out"), Action::SignOut);
        assert_eq!(action("status"), Action::Status);
        assert_eq!(action("trust"), Action::Trust);
        assert_eq!(action("start"), Action::Start);
        assert_eq!(action("stop"), Action::Stop);
        assert_eq!(action("run"), Action::Run);
        assert_eq!(action("remote-control on"), Action::RemoteControl(true));
        assert_eq!(action("remote-control off"), Action::RemoteControl(false));
        assert_eq!(
            action("folder allow /srv/a"),
            Action::AllowFolder("/srv/a".into())
        );
        assert_eq!(action("folder remove a"), Action::RemoveFolder("a".into()));
    }

    #[test]
    fn mistakes_are_refused() {
        for line in [
            "sign-in",
            "sign-in --server",
            "sign-in --server https://a.example extra",
            "sign-out --server https://a.example",
            "remote-control",
            "remote-control maybe",
            "folder allow",
            "folder allow a b",
            "folder allow --force",
            "run --channel a/b",
            "trust phone",
            "start now",
            "status --bogus",
        ] {
            assert!(order(line).unwrap().is_err(), "{line}");
        }
    }

    #[test]
    fn the_apps_own_arguments_stay_as_they_were() {
        for line in [
            "",
            "--session a-1 --channel rel",
            "status --session a-1 --channel rel",
            "stop --session a-1 --channel rel",
            "bridge --session a-1 --channel rel",
        ] {
            assert!(order(line).is_none(), "{line}");
        }
    }
}
