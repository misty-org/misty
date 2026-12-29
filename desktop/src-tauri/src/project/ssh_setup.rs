//! Sets up `misty-agents` on an SSH server, and lets the person choose a folder there.
//!
//! Nothing changes on the server until the person confirms. Everything runs as them, over their own `ssh`.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use misty_core::protocol::remote::{control_path, explain, ssh_args_with_options, Remote};
use misty_core::protocol::SessionPaths;
use serde::Serialize;
use serde_json::Value;

use super::linux_agents::{self, Cpu};
use super::ssh_bridge::{disconnect, resolve_remote, ssh_binary, unreachable, APP_VERSION};

const ASK_TIMEOUT: Duration = Duration::from_secs(45);
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(20 * 60);
/// Marks Misty's lines, since a server's own shell files may print more.
pub(super) const MARK: &str = "misty-setup:";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshHostProbe {
    pub remote: String,
    pub target: String,
    pub reachable: bool,
    pub os: Option<String>,
    pub arch: Option<String>,
    pub host_installed: bool,
    pub host_running: bool,
    /// Another version of Misty is there.
    pub outdated: bool,
    pub can_install: bool,
    pub install_summary: String,
    /// Why the server can't be used, or why Misty can't be set up there.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshHostInstallResult {
    pub installed: bool,
    pub running: bool,
    pub message: String,
}

struct Server {
    ssh: std::path::PathBuf,
    remote: Remote,
    channel: String,
    session: String,
}

struct Ran {
    ok: bool,
    said: String,
    errors: String,
}

/// What is on the server now.
#[derive(Debug, Default, PartialEq)]
struct Found {
    os: Option<String>,
    arch: Option<String>,
    /// None when nothing is installed. Empty when the server can't work it out.
    sha256: Option<String>,
    status: Option<Value>,
}

/// One word for `sh`, whatever it holds.
pub(super) fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

impl Server {
    fn at(paths: &SessionPaths, remote_key: &str) -> Result<Self, String> {
        let remote = resolve_remote(paths, remote_key)?;
        let session = remote
            .session
            .clone()
            .filter(|session| !session.is_empty())
            .unwrap_or_else(|| paths.session.clone());
        misty_core::protocol::paths::validate_name(&paths.channel)?;
        misty_core::protocol::paths::validate_name(&session)?;
        Ok(Self {
            ssh: ssh_binary()?,
            remote,
            channel: paths.channel.clone(),
            session,
        })
    }

    /// The program's path there, for inside double quotes.
    fn program(&self) -> String {
        format!(
            "${{MISTY_DATA_ROOT:-$HOME}}/.misty/shared/host/{}/{}/remote/misty-agents",
            self.channel, self.session
        )
    }

    fn names(&self) -> String {
        format!("--session {} --channel {}", self.session, self.channel)
    }

    /// Runs a script with `sh`, whichever shell the person uses there.
    async fn run(
        &self,
        script: &str,
        input: Option<&Path>,
        limit: Duration,
    ) -> Result<Ran, String> {
        let command = format!("sh -c {}", quoted(script));
        let mut args = ssh_args_with_options(
            &self.remote.target,
            None,
            &command,
            self.remote.forward_agent,
        );
        // Uses the lasting connection when there is one, and never leaves one behind.
        #[cfg(unix)]
        args.splice(
            0..0,
            [
                "-o".to_owned(),
                "ControlMaster=no".to_owned(),
                "-o".to_owned(),
                format!("ControlPath={}", control_path().display()),
            ],
        );
        let stdin = match input {
            Some(path) => Stdio::from(open(path)?),
            None => Stdio::null(),
        };
        let output = tokio::process::Command::new(&self.ssh)
            .args(&args)
            .stdin(stdin)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .output();
        let output = tokio::time::timeout(limit, output)
            .await
            .map_err(|_| format!("{} took too long to answer.", self.remote.name))?
            .map_err(|error| format!("Misty couldn\u{2019}t start ssh: {error}"))?;
        let errors = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        // ssh's own failures end with 255.
        if output.status.code() == Some(255) {
            let why = explain(&errors).map_or(errors, str::to_owned);
            return Err(unreachable(&self.remote.name, &why));
        }
        Ok(Ran {
            ok: output.status.success(),
            said: String::from_utf8_lossy(&output.stdout).into_owned(),
            errors,
        })
    }

    /// Asks the program there, which answers with one line of JSON.
    async fn ask(&self, words: &[&str], restart: bool) -> Result<Value, String> {
        let words: Vec<String> = words.iter().map(|word| quoted(word)).collect();
        let script = format!(
            "f=\"{}\"; [ -x \"$f\" ] || {{ echo {MARK}missing; exit 1; }}; exec \"$f\" host ssh {}{} -- {}",
            self.program(),
            self.names(),
            if restart { " --restart" } else { "" },
            words.join(" "),
        );
        let ran = self.run(&script, None, ASK_TIMEOUT).await?;
        if marked(&ran.said, "missing").is_some() {
            return Err(format!(
                "host_not_ready: Misty isn\u{2019}t set up on {} yet.",
                self.remote.name
            ));
        }
        let Some(answer) = answered(&ran.said) else {
            return Err(format!(
                "host_outdated: Update Misty on {} first.",
                self.remote.name
            ));
        };
        match answer["error"].as_str() {
            Some(error) => Err(capitalized(error)),
            None => Ok(answer),
        }
    }

    async fn look(&self) -> Result<Found, String> {
        let program = self.program();
        let names = self.names();
        let script = format!(
            "f=\"{program}\"; echo \"{MARK}os=$(uname -s)\"; echo \"{MARK}arch=$(uname -m)\"; \
if [ -x \"$f\" ]; then \
s=$( (sha256sum \"$f\" || shasum -a 256 \"$f\") 2>/dev/null | cut -c1-64); echo \"{MARK}sha256=$s\"; \
\"$f\" host ssh status {names}; fi; true"
        );
        let ran = self.run(&script, None, ASK_TIMEOUT).await?;
        Ok(found(&ran.said))
    }

    async fn upload(&self, file: &Path, sha256: &str) -> Result<(), String> {
        let name = &self.remote.name;
        let ran = self
            .run(&self.upload_script(sha256), Some(file), UPLOAD_TIMEOUT)
            .await?;
        if ran.ok {
            return Ok(());
        }
        let why = marked(&ran.said, "failed=").unwrap_or_default();
        Err(match why {
            "folder" => format!(
                "Misty couldn\u{2019}t make its folder on {name}. {}",
                ran.errors
            ),
            "copy" => format!(
                "Misty couldn\u{2019}t copy its program to {name}. {}",
                ran.errors
            ),
            "checksum" => {
                format!("Misty\u{2019}s program didn\u{2019}t arrive whole on {name}. Try again.")
            }
            "run" => format!(
                "Misty\u{2019}s program doesn\u{2019}t run on {name}. {}",
                ran.errors
            ),
            _ => format!("Misty couldn\u{2019}t be set up on {name}. {}", ran.errors),
        }
        .trim()
        .to_owned())
    }

    /// The new program replaces the old one only after it arrived whole and ran. It has a folder of its own until
    /// then, since it goes by its name.
    fn upload_script(&self, sha256: &str) -> String {
        format!(
            "umask 077; f=\"{program}\"; d=\"$f.new.$$\"; n=\"$d/misty-agents\"; \
no() {{ rm -rf \"$d\"; echo \"{MARK}failed=$1\"; exit 1; }}; \
trap 'rm -rf \"$d\"' HUP INT TERM; \
mkdir -p \"$d\" || no folder; \
cat > \"$n\" || no copy; \
s=$( (sha256sum \"$n\" || shasum -a 256 \"$n\") 2>/dev/null | cut -c1-64); \
[ \"$s\" = {sha256} ] || no checksum; \
chmod 700 \"$n\" || no copy; \
\"$n\" host ssh status {names} >/dev/null || no run; \
mv -f \"$n\" \"$f\" || no copy; rmdir \"$d\"",
            program = self.program(),
            names = self.names(),
        )
    }
}

#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "reads only Misty's own program"
)]
fn open(path: &Path) -> Result<std::fs::File, String> {
    std::fs::File::open(path).map_err(|error| error.to_string())
}

pub(super) fn marked<'a>(said: &'a str, name: &str) -> Option<&'a str> {
    said.lines()
        .find_map(|line| line.trim().strip_prefix(MARK)?.strip_prefix(name))
}

fn answered(said: &str) -> Option<Value> {
    said.lines().rev().find_map(|line| {
        serde_json::from_str::<Value>(line.trim())
            .ok()
            .filter(Value::is_object)
    })
}

fn found(said: &str) -> Found {
    let word = |name: &str| {
        marked(said, name)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    Found {
        os: word("os="),
        arch: word("arch="),
        sha256: marked(said, "sha256=").map(str::to_owned),
        status: answered(said),
    }
}

fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    let mut out: String = letters
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    out.push_str(letters.as_str());
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

/// The program for that server, or why there is none.
fn program_for(found: &Found) -> Result<linux_agents::Program, String> {
    let os = found.os.as_deref().unwrap_or("an unknown system");
    if os != "Linux" {
        return Err(format!(
            "Misty can only set up Linux servers by itself, and this one runs {os}."
        ));
    }
    let machine = found.arch.as_deref().unwrap_or("an unknown processor");
    let cpu = Cpu::named(machine)
        .ok_or_else(|| format!("Misty isn\u{2019}t built for servers with {machine}."))?;
    linux_agents::find(cpu)
}

impl Found {
    fn version(&self) -> Option<&str> {
        self.status.as_ref()?["version"].as_str()
    }

    fn running(&self) -> bool {
        self.status
            .as_ref()
            .is_some_and(|status| status["running"] == true && status["open"] == true)
    }

    fn outdated(&self) -> bool {
        self.sha256.is_some() && self.version() != Some(APP_VERSION)
    }
}

#[tauri::command]
pub async fn project_ssh_probe<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    remote: String,
) -> Result<SshHostProbe, String> {
    super::person_window(&webview)?;
    let server = Server::at(&crate::host::current_paths()?, &remote)?;
    let install_summary = format!(
        "~/.misty/shared/host/{}/{}/remote/misty-agents",
        server.channel, server.session
    );
    let looked = server.look().await;
    let seen = looked.as_ref().ok();
    let program = seen.map(program_for);
    let installed = seen.is_some_and(|found| found.sha256.is_some());
    let outdated = seen.is_some_and(Found::outdated);
    Ok(SshHostProbe {
        reachable: looked.is_ok(),
        os: seen.and_then(|found| found.os.clone()),
        arch: seen.and_then(|found| found.arch.clone()),
        host_installed: installed,
        host_running: seen.is_some_and(Found::running),
        outdated,
        can_install: matches!(program, Some(Ok(_))) || (installed && !outdated),
        install_summary,
        error: match (&looked, program) {
            (Err(error), _) => Some(error.clone()),
            (_, Some(Err(error))) if !installed || outdated => Some(error),
            _ => None,
        },
        remote: server.remote.name,
        target: server.remote.target,
    })
}

/// Installs or updates `misty-agents` on a server and starts it. The person confirmed this first.
#[tauri::command]
pub async fn project_ssh_install_host<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    remote: String,
) -> Result<SshHostInstallResult, String> {
    super::person_window(&webview)?;
    let server = Server::at(&crate::host::current_paths()?, &remote)?;
    let seen = server.look().await?;
    let program = program_for(&seen);
    let current = seen.sha256.is_some() && !seen.outdated();
    match program {
        Ok(program) if seen.sha256.as_deref() != Some(program.sha256.as_str()) => {
            let file = program.file().await?;
            disconnect(&remote).await;
            server.upload(&file, &program.sha256).await?;
        }
        Ok(_) => {}
        // The right version is already there, so it only has to start.
        Err(_) if current => {}
        Err(error) => return Err(error),
    }
    disconnect(&remote).await;
    let status = match server.ask(&["start"], true).await {
        Ok(status) => status,
        Err(error) => {
            return Ok(SshHostInstallResult {
                installed: true,
                running: false,
                message: format!(
                    "Misty is on {} but didn\u{2019}t start. {error}",
                    server.remote.name
                ),
            })
        }
    };
    let name = &server.remote.name;
    let running = status["running"] == true && status["open"] == true;
    Ok(SshHostInstallResult {
        installed: true,
        running,
        message: match (running, status["service"] == true) {
            (true, true) => format!("Misty is running on {name}."),
            (true, false) => format!(
                "Misty is running on {name}. If the server restarts, set it up again from here."
            ),
            (false, _) => format!("Misty is on {name} but isn\u{2019}t running."),
        },
    })
}

/// The folders inside one on a server, starting at the person's home folder.
#[tauri::command]
pub async fn project_ssh_folders<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    remote: String,
    folder: Option<String>,
) -> Result<Value, String> {
    super::person_window(&webview)?;
    let server = Server::at(&crate::host::current_paths()?, &remote)?;
    match folder.as_deref() {
        Some(folder) => server.ask(&["folders", folder], false).await,
        None => server.ask(&["folders"], false).await,
    }
}

/// Lets Misty work in a folder on a server. The person chose it there with their own sign-in.
#[tauri::command]
pub async fn project_ssh_allow_folder<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    remote: String,
    folder: String,
) -> Result<String, String> {
    super::person_window(&webview)?;
    let server = Server::at(&crate::host::current_paths()?, &remote)?;
    let answer = server.ask(&["allow", &folder], false).await?;
    answer["path"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "That folder can\u{2019}t be used.".to_owned())
}

#[cfg(test)]
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
mod tests {
    use super::*;

    #[test]
    fn what_a_servers_own_shell_prints_is_left_out() {
        let said = "Welcome {friend}\nmisty-setup:os=Linux\nmisty-setup:arch=aarch64\nmisty-setup:sha256=ab\n{\"version\":\"0\",\"running\":true,\"open\":true}\nbye\n";
        let seen = found(said);
        assert_eq!(seen.os.as_deref(), Some("Linux"));
        assert!(seen.running() && seen.outdated());
        let empty = found("misty-setup:os=Darwin\nmisty-setup:arch=arm64\n");
        assert!(!empty.running() && !empty.outdated());
        assert!(program_for(&empty).unwrap_err().contains("Linux"));
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_arrives_broken_never_replaces_the_one_there() {
        use sha2::{Digest as _, Sha256};
        let home = tempfile::tempdir().unwrap();
        let server = Server {
            ssh: "ssh".into(),
            remote: Remote {
                name: "box".into(),
                target: "box".into(),
                forward_agent: false,
                session: None,
            },
            channel: "rel".into(),
            session: "a-1".into(),
        };
        let send = |program: &str, sum: &str| {
            let sent = home.path().join("sent");
            std::fs::write(&sent, program).unwrap();
            let output = std::process::Command::new("sh")
                .args([
                    "-c",
                    &format!("sh -c {}", quoted(&server.upload_script(sum))),
                ])
                .env("MISTY_DATA_ROOT", home.path())
                .stdin(std::fs::File::open(sent).unwrap())
                .output()
                .unwrap();
            let said = String::from_utf8(output.stdout).unwrap();
            marked(&said, "failed=").map(str::to_owned)
        };
        let sum = |text: &str| hex::encode(Sha256::digest(text));
        let there = home.path().join(".misty/shared/host/rel/a-1/remote");
        // Like the real one, it is nothing by another name.
        let good = "#!/bin/sh\n[ \"${0##*/}\" = misty-agents ]\n";
        assert_eq!(send(good, &sum(good)), None);
        assert_eq!(send("cut off", &sum(good)).as_deref(), Some("checksum"));
        let broken = "#!/bin/sh\nexit 1\n";
        assert_eq!(send(broken, &sum(broken)).as_deref(), Some("run"));
        assert_eq!(
            std::fs::read_to_string(there.join("misty-agents")).unwrap(),
            good
        );
        assert_eq!(std::fs::read_dir(there).unwrap().count(), 1);
    }

    #[test]
    fn a_folders_name_stays_one_word_for_the_shell() {
        let word = quoted("it's; rm -rf $HOME");
        assert_eq!(word, "'it'\\''s; rm -rf $HOME'");
    }
}
