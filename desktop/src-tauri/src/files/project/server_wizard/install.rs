//! Installs, updates and backs up the Misty server on the person's own machine, one step at a time.
//!
//! Every step can run again: it finds what is there and goes on from it. The server's own settings checker and setup
//! container do the rest of the work.

use std::collections::VecDeque;
use std::time::Duration;

use serde::Serialize;

use super::checks::{self, script, CODE};
use super::remote::{Host, Ran};
use super::settings::{self, Upload};
use super::Problem;
use crate::project::ssh_setup::quoted;

const REPOSITORY: &str = "https://github.com/misty-org/misty-server.git";
const IMAGES: &str = "ghcr.io/misty-org/misty-server";
const QUICK: Duration = Duration::from_secs(2 * 60);
const LONG: Duration = Duration::from_secs(30 * 60);
const KEPT_LINES: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Action {
    Install,
    Update,
    Backup,
    Google,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Step {
    Server,
    Docker,
    Code,
    Settings,
    Backup,
    Start,
    Connect,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Event {
    pub(super) address: String,
    pub(super) action: Action,
    pub(super) step: Step,
    pub(super) line: Option<String>,
    pub(super) done: bool,
    pub(super) ok: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Done {
    pub(super) ok: bool,
    pub(super) problems: Vec<Problem>,
    pub(super) version: String,
    pub(super) url: String,
}

/// How the server is asked whether it answers, from this computer.
#[derive(Clone, Debug)]
pub(super) struct Site {
    /// Where to ask instead of the server's own address. Only tests set it.
    pub(super) base: Option<String>,
    pub(super) tries: u32,
    pub(super) pause: Duration,
}

impl Default for Site {
    fn default() -> Self {
        Self {
            base: None,
            tries: 36,
            pause: Duration::from_secs(5),
        }
    }
}

type Tell<'a> = &'a (dyn Fn(Event) + Send + Sync);

pub(super) struct Job<'a> {
    host: &'a Host,
    address: &'a str,
    action: Action,
    /// Never part of an event, whatever a program there prints.
    secret: String,
    tell: Tell<'a>,
    site: Site,
    version: String,
    hostname: String,
}

pub(super) struct Install<'a> {
    pub(super) hostname: &'a str,
    pub(super) token: &'a str,
    pub(super) owner_email: Option<&'a str>,
    pub(super) version: Option<&'a str>,
}

type Worked<T = ()> = Result<T, Vec<Problem>>;

const DOCKER: &str = r#"has() { command -v "$1" >/dev/null 2>&1; }
ready() { has docker && dk compose version >/dev/null 2>&1 && dk info >/dev/null 2>&1; }
if ! has git || ! has curl; then
  echo "Installing git and curl"
  if has apt-get; then
    admin apt-get -o DPkg::Lock::Timeout=300 update -q && admin env DEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=300 install -y -q git curl ca-certificates || no tools
  elif has dnf; then admin dnf install -y -q git curl ca-certificates || no tools
  elif has yum; then admin yum install -y -q git curl ca-certificates || no tools
  elif has zypper; then admin zypper --non-interactive install git curl ca-certificates || no tools
  else no tools; fi
fi
if ! ready && has docker && has systemctl; then admin systemctl enable --now docker >/dev/null 2>&1; fi
if ! ready; then
  echo "Installing Docker"
  f=$(mktemp) || no docker
  curl -fsSL https://get.docker.com -o "$f" && admin sh "$f"; ended=$?
  rm -f "$f"
  [ "$ended" = 0 ] || no docker
  if has systemctl; then admin systemctl enable --now docker >/dev/null 2>&1; fi
fi
ready || no docker
"#;

const GET_CODE: &str = r#"if [ -d "$code/.git" ]; then
  cd "$code" && git fetch -q --tags origin main || no fetch
elif [ -e "$code" ]; then no taken
else
  git clone -q "$from" "$code" || no fetch
  cd "$code" || no fetch
fi
[ -n "$v" ] || v=$(newest)
git checkout -q --detach "$v" || no version
umask 077
{ grep -v '^MISTY_\(API\|TOOLS\)_IMAGE=' .env 2>/dev/null; echo "MISTY_API_IMAGE=$images-api:$v"; echo "MISTY_TOOLS_IMAGE=$images-tools:$v"; } > .env.new && mv -f .env.new .env || no write
say "version=$v"
"#;

const START: &str = r#"cd "$code" 2>/dev/null || no missing
echo "Downloading Misty. This can take a few minutes."
dk compose pull -q || no pull
echo "Starting Misty"
dk compose up -d $again || { dk compose logs --no-color --no-log-prefix --tail 25 settings setup migrate api; no start; }
"#;

const BACK_UP: &str = r#"cd "$code" 2>/dev/null || no missing
dk compose exec -T backups misty-setup backup --now || no backup
"#;

/// A release or one exact commit, since images have no other names.
fn checked_version(version: &str) -> Result<&str, Problem> {
    let version = version.trim();
    let release = version.strip_prefix('v').is_some_and(|numbers| {
        let parts: Vec<&str> = numbers.split('.').collect();
        parts.len() == 3
            && parts.iter().all(|part| {
                !part.is_empty()
                    && part.len() <= 6
                    && part.bytes().all(|byte| byte.is_ascii_digit())
            })
    });
    let commit = version.len() == 40 && version.bytes().all(|byte| byte.is_ascii_hexdigit());
    (version.is_empty() || release || commit)
        .then_some(version)
        .ok_or_else(|| {
            Problem::new(
                "Misty\u{2019}s server has no version by that name.",
                "Leave the version out to get the newest one.",
            )
        })
}

impl<'a> Job<'a> {
    pub(super) fn new(
        host: &'a Host,
        address: &'a str,
        action: Action,
        tell: Tell<'a>,
        site: Site,
    ) -> Self {
        Self {
            host,
            address,
            action,
            secret: String::new(),
            tell,
            site,
            version: String::new(),
            hostname: String::new(),
        }
    }

    fn say(&self, step: Step, line: Option<String>, done: bool, ok: bool) {
        (self.tell)(Event {
            address: self.address.to_owned(),
            action: self.action,
            step,
            line,
            done,
            ok,
        });
    }

    /// One step as the screen shows it: its lines, and how it ended.
    fn ended<T>(&self, step: Step, end: Result<T, Vec<Problem>>) -> Worked<T> {
        self.say(step, None, true, end.is_ok());
        end
    }

    /// A script of one step. A reason it gave itself becomes a problem people can act on.
    async fn run(
        &self,
        step: Step,
        script: &str,
        input: Option<&[u8]>,
        limit: Duration,
    ) -> Worked<Ran> {
        let mut heard: VecDeque<String> = VecDeque::new();
        let ran = self
            .host
            .run(script, input, limit, &mut |line| {
                let line = self.shown(line);
                if heard.len() == KEPT_LINES {
                    heard.pop_front();
                }
                heard.push_back(line.clone());
                self.say(step, Some(line), false, true);
            })
            .await
            .map_err(|trouble| vec![trouble.problem(self.address)])?;
        if ran.ok {
            return Ok(ran);
        }
        let heard: Vec<String> = heard.into();
        Err(vec![explained(
            ran.word("failed").unwrap_or_default(),
            &heard,
            self.address,
        )])
    }

    fn shown(&self, line: &str) -> String {
        let line = misty_agents::engine::redact::redact_secrets(line);
        if self.secret.is_empty() {
            line
        } else {
            line.replace(&self.secret, "[hidden]")
        }
    }

    /// Checks the server once more, since days can pass between the steps of the wizard.
    async fn look(&mut self) -> Worked<checks::ServerFacts> {
        let looked = checks::server(self.host, self.address).await;
        if looked.problems.is_empty() {
            self.hostname.clone_from(&looked.facts.hostname);
            Ok(looked.facts)
        } else {
            Err(looked.problems)
        }
    }

    async fn look_installed(&mut self) -> Worked {
        let end = match self.look().await {
            Ok(facts) if facts.installed => Ok(()),
            Ok(_) => Err(vec![checks::not_installed(self.address)]),
            Err(problems) => Err(problems),
        };
        self.ended(Step::Server, end)
    }

    async fn get_code(&mut self, version: &str) -> Worked {
        let body = format!(
            "v={}\nfrom={}\nimages={IMAGES}\n{GET_CODE}",
            quoted(version),
            quoted(REPOSITORY),
        );
        let end = self.run(Step::Code, &script(&body), None, LONG).await;
        if let Ok(ran) = &end {
            self.version = ran.word("version").unwrap_or_default().to_owned();
        }
        self.ended(Step::Code, end).map(|_| ())
    }

    async fn write_settings(&self, make: impl FnOnce(&str) -> Result<Upload, Problem>) -> Worked {
        let end = async {
            let old = self
                .run(Step::Settings, &settings::read_script(), None, QUICK)
                .await?;
            let old = settings::read_conf(old.word("conf"));
            let upload = make(&old).map_err(|problem| vec![problem])?;
            self.run(Step::Settings, &upload.script, Some(&upload.input), QUICK)
                .await
        }
        .await;
        self.ended(Step::Settings, end).map(|_| ())
    }

    /// `again` starts every part anew, for settings that are only read then.
    async fn start(&self, again: bool) -> Worked {
        let body = format!(
            "again={}\n{START}",
            if again { "--force-recreate" } else { "" }
        );
        let end = self.run(Step::Start, &script(&body), None, LONG).await;
        self.ended(Step::Start, end).map(|_| ())
    }

    async fn back_up(&self) -> Worked {
        let end = self.run(Step::Backup, &script(BACK_UP), None, LONG).await;
        self.ended(Step::Backup, end).map(|_| ())
    }

    /// Asks the server's own address from here, the way every app will.
    async fn connect(&self) -> Worked {
        let end = if answers(&self.site, &self.hostname).await {
            Ok(())
        } else {
            Err(vec![Problem::new(
                format!(
                    "The server started, but https://{} doesn\u{2019}t answer yet.",
                    self.hostname
                ),
                "A new address can take a few minutes. Wait a little, then try again. Trying again is safe.",
            )])
        };
        self.ended(Step::Connect, end)
    }

    async fn install_steps(&mut self, install: &Install<'_>) -> Worked {
        let end = match self.look().await {
            Ok(facts) if facts.installed && facts.hostname != install.hostname => {
                Err(vec![Problem::new(
                    format!("This server already runs Misty as {}.", facts.hostname),
                    "Use that address, or install on another server. A Misty server can\u{2019}t change its address.",
                )])
            }
            other => other.map(|_| ()),
        };
        self.ended(Step::Server, end)?;
        install.hostname.clone_into(&mut self.hostname);
        let end = self.run(Step::Docker, &script(DOCKER), None, LONG).await;
        self.ended(Step::Docker, end)?;
        self.get_code(install.version.unwrap_or_default()).await?;
        self.write_settings(|old| {
            settings::install(old, install.hostname, install.owner_email, install.token)
        })
        .await?;
        self.start(true).await?;
        self.connect().await
    }

    pub(super) async fn install(mut self, install: Install<'_>) -> Done {
        install.token.clone_into(&mut self.secret);
        let end = match checked_version(install.version.unwrap_or_default()) {
            Ok(_) => self.install_steps(&install).await,
            Err(problem) => Err(vec![problem]),
        };
        self.done(end)
    }

    pub(super) async fn update(mut self, version: &str) -> Done {
        let end = async {
            let version = checked_version(version).map_err(|problem| vec![problem])?;
            self.look_installed().await?;
            self.back_up().await?;
            self.get_code(version).await?;
            self.start(false).await?;
            self.connect().await
        }
        .await;
        self.done(end)
    }

    pub(super) async fn backup(mut self) -> Done {
        let end = match self.look_installed().await {
            Ok(()) => self.back_up().await,
            Err(problems) => Err(problems),
        };
        self.done(end)
    }

    pub(super) async fn google(mut self, id: &str, secret: &str) -> Done {
        secret.clone_into(&mut self.secret);
        let end = async {
            self.look_installed().await?;
            self.write_settings(|old| settings::google(old, id, secret))
                .await?;
            self.start(true).await?;
            self.connect().await
        }
        .await;
        self.done(end)
    }

    fn done(self, end: Worked) -> Done {
        let problems = end.err().unwrap_or_default();
        Done {
            ok: problems.is_empty(),
            problems,
            url: if self.hostname.is_empty() {
                String::new()
            } else {
                format!("https://{}", self.hostname)
            },
            version: self.version,
        }
    }
}

async fn answers(site: &Site, hostname: &str) -> bool {
    let Ok(client) = crate::config::support::http_client() else {
        return false;
    };
    let base = site
        .base
        .clone()
        .unwrap_or_else(|| format!("https://{hostname}"));
    for _ in 0..site.tries {
        // The name is only a few seconds old after an install, and a "no such name" would be remembered.
        tokio::time::sleep(site.pause).await;
        let answer = client
            .get(format!("{base}/health"))
            .timeout(Duration::from_secs(10))
            .send()
            .await;
        if answer.is_ok_and(|answer| answer.status().is_success()) {
            return true;
        }
    }
    false
}

/// What a program there said that people can do something about, before the step's own reason.
fn known(heard: &[String]) -> Option<Problem> {
    let said = |words: &str| {
        heard
            .iter()
            .rev()
            .find(|line| line.to_ascii_lowercase().contains(words))
    };
    if said("no space left").is_some() {
        return Some(Problem::new(
            "The server has no free space left.",
            "Delete what you don\u{2019}t need there, or give it a bigger disk at your provider. Then try again.",
        ));
    }
    if said("could not get lock").is_some() || said("is another process using it").is_some() {
        return Some(Problem::new(
            "The server is still updating itself.",
            "New servers do this at first. Wait a few minutes, then try again.",
        ));
    }
    if said("already allocated").is_some() || said("address already in use").is_some() {
        return Some(Problem::new(
            "Another program on the server uses one of the ports Misty needs.",
            "Misty needs 7881, 7882, 3478 and 8081. Stop the other program, or use a server of its own for Misty.",
        ));
    }
    if ["manifest unknown", "no matching manifest", ": not found"]
        .into_iter()
        .any(|words| said(words).is_some())
    {
        return Some(Problem::new(
            "This version of Misty\u{2019}s server isn\u{2019}t ready to download yet.",
            "Try again in an hour.",
        ));
    }
    if said("toomanyrequests").is_some() {
        return Some(Problem::new(
            "Docker lets this server download only so much in an hour.",
            "Wait an hour, then try again.",
        ));
    }
    if said("record for something else").is_some() || said("dns records; keep none").is_some() {
        return Some(Problem::new(
            "The address already points somewhere else.",
            "Delete its record under DNS in Cloudflare, then try again.",
        ));
    }
    if said("cloudflare refused").is_some() || said("api token can see no zone").is_some() {
        return Some(Problem::new(
            "Cloudflare refused what the server asked for.",
            "Go back to the Cloudflare step and check the token\u{2019}s permissions, and that storage is on.",
        ));
    }
    if let Some(line) = said("missing ").filter(|line| line.contains(" in ") && line.contains('_'))
    {
        return Some(Problem::new(
            format!("The server\u{2019}s settings aren\u{2019}t complete: {}.", tail(line)),
            "Try again with the token typed in once more. If it still fails, add the setting on the server.",
        ));
    }
    None
}

fn tail(line: &str) -> String {
    line.trim()
        .trim_end_matches('.')
        .chars()
        .take(300)
        .collect()
}

fn explained(failed: &str, heard: &[String], address: &str) -> Problem {
    if let Some(problem) = known(heard) {
        return problem;
    }
    let last = heard
        .iter()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map(|line| format!(" The last line there: {}.", tail(line)))
        .unwrap_or_default();
    let (what, fix) = match failed {
        "missing" => return checks::not_installed(address),
        "tools" => ("Misty couldn\u{2019}t install git and curl on the server.", "Install them there, then try again."),
        "docker" => (
            "Docker couldn\u{2019}t be installed on the server.",
            "Use a fresh server with Ubuntu 24.04, or install Docker there yourself, then try again.",
        ),
        "taken" => {
            return Problem::new(
                format!("The folder ~/{CODE} on the server holds something else."),
                "Rename that folder on the server, then try again.",
            )
        }
        "fetch" => (
            "The server couldn\u{2019}t download Misty from GitHub.",
            "Check that the server can reach the internet, then try again.",
        ),
        "version" => (
            "The server couldn\u{2019}t switch to that version.",
            "Someone may have changed files in ~/misty-server. Undo those changes there, then try again.",
        ),
        "write" => (
            "Misty couldn\u{2019}t write the settings on the server.",
            "Check that this user owns ~/.misty and ~/misty-server there, then try again.",
        ),
        "token" => {
            return Problem::new(
                "The server has no Cloudflare token yet.",
                "Go back to the Cloudflare step and paste the token.",
            )
        }
        "pull" => (
            "The server couldn\u{2019}t download Misty\u{2019}s programs.",
            "Check that the server can reach the internet, then try again.",
        ),
        "start" => ("Misty\u{2019}s server didn\u{2019}t start.", "Try again. Trying again is safe."),
        "backup" => (
            "The backup didn\u{2019}t work, so nothing else was changed.",
            "Check the server\u{2019}s health. Installing again starts what stopped, and changes none of your data.",
        ),
        _ => ("The server stopped in the middle.", "Try again. Trying again is safe."),
    };
    Problem::new(format!("{what}{last}"), fix)
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;
