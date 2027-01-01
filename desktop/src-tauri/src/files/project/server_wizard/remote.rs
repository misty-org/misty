//! Runs Misty's own scripts on the person's server, through their own `ssh`, and learns the server's key.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use base64::Engine as _;
use misty_core::protocol::remote::{ssh_args_with_options, validate_target};
use serde::Serialize;
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncBufReadExt as _, AsyncRead, AsyncWriteExt as _, BufReader};
use tokio::sync::mpsc;

use super::Problem;
use crate::project::ssh_bridge::ssh_binary;
use crate::project::ssh_setup::{marked, quoted, MARK};

const KNOWN_HOSTS: &str = "server_wizard_known_hosts";
const LOOK_LIMIT: Duration = Duration::from_secs(20);
const MOST_SAID: usize = 1024 * 1024;
const MOST_ERRORS: usize = 16 * 1024;
const LONGEST_LINE: usize = 2_000;

/// What `ssh` itself says it would do for an address, with the person's own settings applied.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Route {
    host: String,
    port: u16,
    known_hosts: Vec<String>,
    /// Another server or program is in between, so the key can't be looked up from here.
    through: bool,
}

pub(super) struct Host {
    ssh: PathBuf,
    keyscan: PathBuf,
    address: String,
    /// Keys the person confirmed in the wizard. Their own SSH files stay as they are.
    confirmed: PathBuf,
    route: Route,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Ran {
    pub(super) ok: bool,
    pub(super) said: String,
    pub(super) errors: String,
}

impl Ran {
    /// One of the script's own answers. An empty one counts as none.
    pub(super) fn word(&self, name: &str) -> Option<&str> {
        marked(&self.said, &format!("{name}=")).filter(|text| !text.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Trouble {
    UnknownKey,
    ChangedKey,
    SignIn,
    Unreachable(String),
    Slow,
    NoSsh(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct HostKey {
    #[serde(rename = "type")]
    pub(super) kind: String,
    pub(super) fingerprint: String,
    #[serde(skip)]
    line: String,
}

impl Trouble {
    fn from(errors: &str) -> Self {
        let lower = errors.to_ascii_lowercase();
        if lower.contains("remote host identification has changed") {
            Self::ChangedKey
        } else if lower.contains("host key verification failed")
            || lower.contains("host key is known")
        {
            Self::UnknownKey
        } else if lower.contains("permission denied")
            || lower.contains("too many authentication failures")
        {
            Self::SignIn
        } else {
            let last = errors.lines().rev().find(|line| !line.trim().is_empty());
            Self::Unreachable(last.unwrap_or_default().trim().chars().take(300).collect())
        }
    }

    pub(super) fn problem(&self, address: &str) -> Problem {
        match self {
            Self::UnknownKey => Problem::new(
                format!("This computer hasn\u{2019}t connected to {address} before."),
                "Compare the key Misty shows with the one at your provider, then confirm it. If Misty shows none, connect once with ssh in a terminal.",
            ),
            Self::ChangedKey => Problem::new(
                format!("{address} shows another key than last time."),
                "If you set the server up again, remove its old key with \u{201c}ssh-keygen -R\u{201d} and its address, then check again. If you didn\u{2019}t, don\u{2019}t go on.",
            ),
            Self::SignIn => Problem::new(
                format!("{address} didn\u{2019}t let this computer sign in."),
                "Add the SSH key Misty shows to the server, at your provider or in ~/.ssh/authorized_keys. Also check the user name before the @. Many providers use root or ubuntu.",
            ),
            Self::Unreachable(why) => Problem::new(
                match why.as_str() {
                    "" => format!("Misty can\u{2019}t reach {address}."),
                    why => format!("Misty can\u{2019}t reach {address}. SSH says: {why}"),
                },
                "Check that the address is right, the server is on, and your provider\u{2019}s firewall lets SSH in.",
            ),
            Self::Slow => Problem::new(
                format!("{address} took too long to answer."),
                "Check your connection, then try again. Trying again is safe.",
            ),
            Self::NoSsh(why) => Problem::new(why.clone(), "Install OpenSSH on this computer, then try again."),
        }
    }
}

enum Heard {
    Said(String),
    Error(String),
}

async fn hear(from: impl AsyncRead + Unpin, to: mpsc::Sender<Heard>, as_line: fn(String) -> Heard) {
    let mut lines = BufReader::new(from).split(b'\n');
    while let Ok(Some(line)) = lines.next_segment().await {
        let text = String::from_utf8_lossy(&line);
        // A progress bar redraws its line. Only what is left of it at the end counts.
        let text = text.trim_end().rsplit('\r').next().unwrap_or_default();
        if to.send(as_line(text.to_owned())).await.is_err() {
            break;
        }
    }
}

fn keep(all: &mut String, line: &str, most: usize) {
    if all.len() + line.len() < most {
        all.push_str(line);
        all.push('\n');
    }
}

impl Host {
    /// `folder` is Misty's own, for the keys the person confirmed.
    pub(super) async fn at(address: &str, folder: &Path) -> Result<Self, Trouble> {
        let ssh = ssh_binary().map_err(Trouble::NoSsh)?;
        let keyscan = which::which("ssh-keyscan").unwrap_or_else(|_| "ssh-keyscan".into());
        Self::with(ssh, keyscan, address, folder).await
    }

    pub(super) async fn with(
        ssh: PathBuf,
        keyscan: PathBuf,
        address: &str,
        folder: &Path,
    ) -> Result<Self, Trouble> {
        let address = address.trim();
        validate_target(address).map_err(|_| {
            Trouble::Unreachable(
                "the address isn\u{2019}t one SSH can use. Write it like root@203.0.113.5".into(),
            )
        })?;
        let said = output(&ssh, &["-G".into(), "--".into(), address.to_owned()]).await?;
        Ok(Self {
            ssh,
            keyscan,
            address: address.to_owned(),
            confirmed: folder.join(KNOWN_HOSTS),
            route: route(&said, address),
        })
    }

    /// The name or number the server is reached at, for the call ports.
    pub(super) fn host(&self) -> &str {
        &self.route.host
    }

    pub(super) fn args(&self, script: &str) -> Vec<String> {
        let command = format!("sh -c {}", quoted(script));
        let mut args = ssh_args_with_options(&self.address, None, &command, false);
        let mut files = self.route.known_hosts.clone();
        files.push(format!("\"{}\"", self.confirmed.display()));
        args.splice(
            0..0,
            [
                "-o".to_owned(),
                format!("UserKnownHostsFile={}", files.join(" ")),
                "-o".to_owned(),
                "ControlMaster=no".to_owned(),
            ],
        );
        args
    }

    /// Runs a script with `sh`. `input` is where anything secret goes, since other people on a server can see the
    /// command itself. `on_line` hears what the script's programs print, but not its own answers.
    pub(super) async fn run(
        &self,
        script: &str,
        input: Option<&[u8]>,
        limit: Duration,
        on_line: &mut (dyn FnMut(&str) + Send),
    ) -> Result<Ran, Trouble> {
        let mut child = tokio::process::Command::new(&self.ssh)
            .args(self.args(script))
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| Trouble::NoSsh(format!("Misty couldn\u{2019}t start ssh: {error}")))?;
        let (send, mut lines) = mpsc::channel(256);
        if let Some(out) = child.stdout.take() {
            tokio::spawn(hear(out, send.clone(), Heard::Said));
        }
        if let Some(errors) = child.stderr.take() {
            tokio::spawn(hear(errors, send.clone(), Heard::Error));
        }
        drop(send);
        let work = async {
            if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
                // A script that ends early doesn't read all of it. Its answer says why.
                let _ = stdin.write_all(input).await;
                let _ = stdin.shutdown().await;
            }
            let mut ran = Ran::default();
            while let Some(heard) = lines.recv().await {
                let line = match &heard {
                    Heard::Said(line) => {
                        keep(&mut ran.said, line, MOST_SAID);
                        line
                    }
                    Heard::Error(line) => {
                        keep(&mut ran.errors, line, MOST_ERRORS);
                        line
                    }
                };
                if !line.trim().is_empty() && !line.trim_start().starts_with(MARK) {
                    let shown: String = line.chars().take(LONGEST_LINE).collect();
                    on_line(&shown);
                }
            }
            (ran, child.wait().await)
        };
        let (mut ran, status) = tokio::time::timeout(limit, work)
            .await
            .map_err(|_| Trouble::Slow)?;
        let status = status.map_err(|error| Trouble::Unreachable(error.to_string()))?;
        // ssh's own failures end with 255.
        if status.code() == Some(255) {
            return Err(Trouble::from(&ran.errors));
        }
        ran.ok = status.success();
        Ok(ran)
    }

    /// The keys the server shows now, the best kind first.
    pub(super) async fn keys(&self) -> Vec<HostKey> {
        if self.route.through || self.route.host.starts_with('-') || self.route.host.is_empty() {
            return Vec::new();
        }
        let args = [
            "-T".to_owned(),
            "10".to_owned(),
            "-p".to_owned(),
            self.route.port.to_string(),
            "--".to_owned(),
            self.route.host.clone(),
        ];
        let said = output(&self.keyscan, &args).await.unwrap_or_default();
        let mut keys: Vec<HostKey> = said.lines().filter_map(host_key).collect();
        keys.sort_by_key(|key| match key.kind.as_str() {
            "ED25519" => 0,
            "ECDSA" => 1,
            _ => 2,
        });
        keys
    }

    /// Remembers the key the person confirmed, if the server still shows exactly that one.
    pub(super) async fn trust(&self, fingerprint: &str) -> Result<(), String> {
        let key = self
            .keys()
            .await
            .into_iter()
            .find(|key| key.fingerprint == fingerprint)
            .ok_or("The server doesn\u{2019}t show the key you confirmed anymore. Check the server again, and compare its key once more.")?;
        let failed = |error: std::io::Error| {
            format!("Misty couldn\u{2019}t keep the server\u{2019}s key: {error}")
        };
        let kept = match misty_core::files::fs::read_to_string(&self.confirmed) {
            Ok(kept) => kept,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(failed(error)),
        };
        // A server that was set up again has a new key, and the old one would still be in the way.
        let name = key.line.split(' ').next().unwrap_or_default().to_owned();
        let mut lines: Vec<&str> = kept
            .lines()
            .filter(|line| line.split(' ').next() != Some(name.as_str()))
            .collect();
        lines.push(&key.line);
        if let Some(folder) = self.confirmed.parent() {
            misty_core::files::fs::create_dir_all(folder).map_err(failed)?;
        }
        misty_core::files::fs::write(&self.confirmed, format!("{}\n", lines.join("\n")))
            .map_err(failed)
    }
}

/// What one of OpenSSH's own programs prints.
async fn output(program: &Path, args: &[String]) -> Result<String, Trouble> {
    let run = tokio::process::Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(LOOK_LIMIT, run)
        .await
        .map_err(|_| Trouble::Slow)?
        .map_err(|error| Trouble::NoSsh(format!("Misty couldn\u{2019}t start ssh: {error}")))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Reads what `ssh -G` prints. A version without it leaves the plain address.
fn route(said: &str, address: &str) -> Route {
    let value = |name: &str| {
        said.lines().find_map(|line| {
            let (key, value) = line.trim().split_once(' ')?;
            key.eq_ignore_ascii_case(name).then(|| value.trim())
        })
    };
    let plain = address.strip_prefix("ssh://").unwrap_or(address);
    let plain = plain.rsplit('@').next().unwrap_or(plain);
    let files: Vec<String> = value("userknownhostsfile")
        .map(|files| files.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default();
    // Names with spaces in them come back in pieces.
    let whole = !files.is_empty()
        && files
            .iter()
            .all(|file| file.starts_with("~/") || Path::new(file).is_absolute());
    Route {
        host: value("hostname").unwrap_or(plain).to_ascii_lowercase(),
        port: value("port")
            .and_then(|port| port.parse().ok())
            .unwrap_or(22),
        known_hosts: if whole {
            files
        } else {
            vec!["~/.ssh/known_hosts".into(), "~/.ssh/known_hosts2".into()]
        },
        through: ["proxyjump", "proxycommand"]
            .iter()
            .any(|name| value(name).is_some_and(|value| value != "none")),
    }
}

/// One line of `ssh-keyscan`, with the fingerprint people compare.
pub(super) fn host_key(line: &str) -> Option<HostKey> {
    let line = line.trim();
    let mut words = line.split_whitespace();
    let (name, kind, key) = (words.next()?, words.next()?, words.next()?);
    if name.starts_with('#') || words.next().is_some() {
        return None;
    }
    let kind = match kind {
        "ssh-ed25519" => "ED25519",
        "ssh-rsa" => "RSA",
        kind if kind.starts_with("ecdsa-sha2-") => "ECDSA",
        _ => return None,
    };
    let blob = base64::engine::general_purpose::STANDARD.decode(key).ok()?;
    let digest = base64::engine::general_purpose::STANDARD_NO_PAD.encode(Sha256::digest(blob));
    Some(HostKey {
        kind: kind.to_owned(),
        fingerprint: format!("SHA256:{digest}"),
        line: line.to_owned(),
    })
}

#[cfg(test)]
#[path = "remote_tests.rs"]
pub(super) mod tests;
