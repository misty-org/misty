//! Looks at the person's server: whether Misty can be installed there, and how it is doing once it is.

use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use super::remote::{Host, HostKey, Ran, Trouble};
use super::Problem;
use crate::project::ssh_setup::MARK;

const LOOK_LIMIT: Duration = Duration::from_secs(90);
/// A server sold with 2 GB shows a little less.
const LEAST_MEMORY_MB: u64 = 1_700;
const LEAST_DISK_GB: u64 = 10;
/// The first Compose that understands the server's compose file.
const LEAST_COMPOSE: (u32, u32) = (2, 26);

/// Where the server's Compose file is, inside the home folder. The self-hosting guide uses the same folder.
pub(super) const CODE: &str = "misty-server";

/// Shell that says which address Misty is set up for there, when it is.
const SET_UP_AS: &str = r#"address() { sed -n 's/^[[:space:]]*MISTY_URL[[:space:]]*=[[:space:]]*//p' "$HOME/.misty/misty.conf" 2>/dev/null | tail -n 1 | tr -d "'\"[:space:]"; }
"#;

/// The newest release, or the newest commit when there is none yet. Runs in the code's folder.
pub(super) const NEWEST: &str = r#"newest() { v=$(git tag -l 'v*' --sort=-v:refname | grep -E '^v[0-9]+[.][0-9]+[.][0-9]+$' | head -n 1); [ -n "$v" ] || v=$(git rev-parse origin/main); echo "$v"; }
"#;

/// What every script here starts with. `no` ends it with a reason, and `dk` is Docker, as an administrator when this
/// person may not use it themselves.
pub(super) fn script(body: &str) -> String {
    format!(
        "say() {{ echo \"{MARK}$1\"; }}\n\
no() {{ say \"failed=$1\"; exit 1; }}\n\
admin() {{ if [ \"$(id -u)\" = 0 ]; then \"$@\"; else sudo -n env HOME=\"$HOME\" \"$@\"; fi; }}\n\
dk() {{ if [ \"$(id -u)\" = 0 ] || docker info >/dev/null 2>&1; then docker \"$@\"; else admin docker \"$@\"; fi; }}\n\
code=\"$HOME/{CODE}\"\n\
export GIT_TERMINAL_PROMPT=0\n\
{SET_UP_AS}{NEWEST}{body}"
    )
}

const LOOK: &str = r#"say "os=$(uname -s)"
say "arch=$(uname -m)"
say "name=$( (. /etc/os-release && echo "$PRETTY_NAME") 2>/dev/null)"
say "cpus=$( (nproc || getconf _NPROCESSORS_ONLN) 2>/dev/null)"
say "memory=$(awk '/^MemTotal:/ {print $2}' /proc/meminfo 2>/dev/null)"
say "disk=$(df -Pk / 2>/dev/null | awk 'NR==2 {print $4}')"
if [ "$(id -u)" = 0 ] || sudo -n true 2>/dev/null; then say admin=yes; fi
say "docker=$(dk version --format '{{.Server.Version}}' 2>/dev/null)"
say "compose=$(dk compose version --short 2>/dev/null)"
if [ -f "$code/compose.yml" ] && [ -n "$(address)" ]; then say installed=yes; say "address=$(address)"; fi
true
"#;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ServerFacts {
    pub(super) os: String,
    pub(super) arch: String,
    pub(super) cpus: u64,
    pub(super) memory_mb: u64,
    pub(super) disk_free_gb: u64,
    pub(super) admin: bool,
    pub(super) docker: Option<String>,
    pub(super) compose: Option<String>,
    pub(super) installed: bool,
    /// The address the Misty server there is set up as. Empty when there is none.
    pub(super) hostname: String,
    pub(super) host_key: Option<HostKey>,
    #[serde(skip)]
    pub(super) linux: bool,
}

fn facts(ran: &Ran) -> ServerFacts {
    let number = |name: &str| {
        ran.word(name)
            .and_then(|text| text.trim().parse::<u64>().ok())
            .unwrap_or(0)
    };
    let word = |name: &str| ran.word(name).map(|text| text.trim().to_owned());
    ServerFacts {
        os: word("name").or_else(|| word("os")).unwrap_or_default(),
        arch: word("arch").unwrap_or_default(),
        cpus: number("cpus"),
        memory_mb: number("memory") / 1024,
        disk_free_gb: number("disk") / 1024 / 1024,
        admin: ran.word("admin").is_some(),
        docker: word("docker"),
        compose: word("compose"),
        installed: ran.word("installed").is_some(),
        hostname: word("address").unwrap_or_default().to_ascii_lowercase(),
        host_key: None,
        linux: ran.word("os") == Some("Linux"),
    }
}

/// `2.29.1`, `v2.29.1` or `2.29.1-desktop.1`.
fn is_older(version: &str, least: (u32, u32)) -> bool {
    let mut parts = version.trim_start_matches('v').split(['.', '-', '+']);
    let mut next = || parts.next().and_then(|part| part.parse::<u32>().ok());
    match (next(), next()) {
        (Some(major), Some(minor)) => (major, minor) < least,
        _ => false,
    }
}

pub(super) fn server_problems(facts: &ServerFacts) -> Vec<Problem> {
    let mut problems = Vec::new();
    if !facts.linux {
        let os = if facts.os.is_empty() {
            "an unknown system"
        } else {
            &facts.os
        };
        problems.push(Problem::new(
            format!("This server runs {os}, and Misty\u{2019}s server needs Linux."),
            "Rent a server with Ubuntu 24.04, or install Ubuntu on this one at your provider.",
        ));
        return problems;
    }
    if !matches!(
        facts.arch.as_str(),
        "x86_64" | "amd64" | "aarch64" | "arm64"
    ) {
        problems.push(Problem::new(
            format!(
                "Misty isn\u{2019}t built for this server\u{2019}s processor ({}).",
                facts.arch
            ),
            "Choose a server with a 64-bit Intel, AMD or ARM processor.",
        ));
    }
    // What an installed server needs is known to be there, so nothing below stands in the way of an update.
    if facts.installed && facts.docker.is_some() {
        return problems;
    }
    if !facts.admin {
        problems.push(Problem::new(
            "This user can\u{2019}t install programs on the server.",
            "Use root in the address, like root@203.0.113.5, or let this user run sudo without a password.",
        ));
    }
    if facts.memory_mb > 0 && facts.memory_mb < LEAST_MEMORY_MB {
        problems.push(Problem::new(
            format!(
                "The server has {} MB of memory, and Misty needs 2 GB.",
                facts.memory_mb
            ),
            "Move it to a bigger plan at your provider. 2 GB of memory and 2 processors are enough.",
        ));
    }
    if facts.disk_free_gb < LEAST_DISK_GB {
        problems.push(Problem::new(
            format!(
                "The server has {} GB of free space, and Misty needs {LEAST_DISK_GB} GB.",
                facts.disk_free_gb
            ),
            "Delete what you don\u{2019}t need there, or give it a bigger disk at your provider.",
        ));
    }
    match facts.compose.as_deref() {
        Some(compose) if is_older(compose, LEAST_COMPOSE) => problems.push(Problem::new(
            format!("Docker Compose {compose} on the server is too old for Misty."),
            "Update Docker on the server, then check again. Misty needs Docker Compose 2.26 or newer.",
        )),
        None if facts.docker.is_some() => problems.push(Problem::new(
            "Docker is on the server, but Docker Compose isn\u{2019}t.",
            "Install the docker-compose-plugin package on the server, then check again.",
        )),
        _ => {}
    }
    problems
}

pub(super) struct Looked {
    pub(super) facts: ServerFacts,
    pub(super) problems: Vec<Problem>,
}

/// Looks without changing anything there.
pub(super) async fn server(host: &Host, address: &str) -> Looked {
    match host.run(&script(LOOK), None, LOOK_LIMIT, &mut |_| {}).await {
        Ok(ran) => {
            let facts = facts(&ran);
            let problems = server_problems(&facts);
            Looked { facts, problems }
        }
        Err(trouble) => {
            let host_key = match trouble {
                Trouble::UnknownKey => host.keys().await.into_iter().next(),
                _ => None,
            };
            Looked {
                problems: vec![trouble.problem(address)],
                facts: ServerFacts {
                    host_key,
                    ..ServerFacts::default()
                },
            }
        }
    }
}

const HEALTH: &str = r#"[ -f "$code/compose.yml" ] && [ -n "$(address)" ] || no missing
cd "$code" || no missing
say "address=$(address)"
git fetch -q --tags origin main 2>/dev/null
say "version=$(git describe --tags --exact-match 2>/dev/null || git rev-parse HEAD)"
say "newest=$(newest)"
say "disk=$(df -Pk / 2>/dev/null | awk 'NR==2 {print $4}')"
dk compose ps -a --format json 2>/dev/null | while IFS= read -r line; do printf '%s\n' "${mark}ps=$line"; done
true
"#;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Service {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) ok: bool,
    pub(super) detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct HealthFacts {
    /// The address this server is set up as. Empty when Misty isn't installed there.
    pub(super) hostname: String,
    pub(super) version: String,
    pub(super) latest: String,
    pub(super) update_available: bool,
    pub(super) disk_free_gb: u64,
    pub(super) services: Vec<Service>,
}

/// The parts of the server in words people know, and whether each only runs once at the start.
const PARTS: &[(&str, &str, bool)] = &[
    ("settings", "Settings", true),
    ("setup", "Cloudflare setup", true),
    ("postgres", "Database", false),
    ("migrate", "Database updates", true),
    ("api", "Misty server", false),
    ("cloudflared", "Cloudflare Tunnel", false),
    ("livekit", "Calls", false),
    ("backups", "Backups", false),
    ("alerts", "Alerts", false),
];

/// What `docker compose ps --format json` says: one object a line, or one list in some versions.
fn services(said: &str) -> Vec<Service> {
    let found: Vec<Value> = said
        .lines()
        .filter_map(|line| line.trim().strip_prefix(MARK)?.strip_prefix("ps="))
        .filter_map(|line| serde_json::from_str(line).ok())
        .flat_map(|value| match value {
            Value::Array(items) => items,
            one => vec![one],
        })
        .collect();
    PARTS
        .iter()
        .map(|(id, name, once)| {
            let part = found.iter().find(|part| part["Service"] == *id);
            let (ok, detail) =
                part.map_or((false, "Not started".to_owned()), |part| state(part, *once));
            Service {
                id: (*id).to_owned(),
                name: (*name).to_owned(),
                ok,
                detail,
            }
        })
        .collect()
}

fn state(part: &Value, once: bool) -> (bool, String) {
    let text = |key: &str| part[key].as_str().unwrap_or_default().to_ascii_lowercase();
    let code = part["ExitCode"].as_i64().unwrap_or(0);
    match (text("State").as_str(), text("Health").as_str()) {
        ("running", "unhealthy") => (false, "Running, but not answering".into()),
        ("running", "starting") => (true, "Starting".into()),
        ("running", _) => (true, "Running".into()),
        ("exited", _) if once && code == 0 => (true, "Done".into()),
        ("exited", _) => (false, format!("Stopped with code {code}")),
        (other, _) => (false, other.to_owned()),
    }
}

pub(super) fn health_problems(facts: &HealthFacts) -> Vec<Problem> {
    let down: Vec<&str> = facts
        .services
        .iter()
        .filter(|service| !service.ok)
        .map(|service| service.name.as_str())
        .collect();
    let mut problems = Vec::new();
    if down.len() == facts.services.len() {
        problems.push(Problem::new(
            "The Misty server isn\u{2019}t running.",
            "Run the install step again. It starts what is there and changes none of your data.",
        ));
    } else if !down.is_empty() {
        problems.push(Problem::new(
            format!("Not working: {}.", down.join(", ")),
            "Run the install step again. If it still doesn\u{2019}t work, its last lines say why.",
        ));
    }
    if facts.disk_free_gb < 2 {
        problems.push(Problem::new(
            format!(
                "The server has only {} GB of free space left.",
                facts.disk_free_gb
            ),
            "Delete what you don\u{2019}t need there, or give it a bigger disk at your provider.",
        ));
    }
    problems
}

pub(super) async fn health(host: &Host, address: &str) -> Result<HealthFacts, Problem> {
    let body = format!("mark={MARK}\n{HEALTH}");
    let ran = host
        .run(&script(&body), None, LOOK_LIMIT, &mut |_| {})
        .await
        .map_err(|trouble| trouble.problem(address))?;
    if !ran.ok {
        return Err(not_installed(address));
    }
    let word = |name: &str| ran.word(name).unwrap_or_default().trim().to_owned();
    let (version, latest) = (word("version"), word("newest"));
    Ok(HealthFacts {
        hostname: word("address").to_ascii_lowercase(),
        update_available: !latest.is_empty() && latest != version,
        latest,
        version,
        disk_free_gb: word("disk").parse::<u64>().unwrap_or(0) / 1024 / 1024,
        services: services(&ran.said),
    })
}

pub(super) fn not_installed(address: &str) -> Problem {
    Problem::new(
        format!("Misty\u{2019}s server isn\u{2019}t on {address}."),
        "Check the address, or install it there first.",
    )
}

#[cfg(test)]
#[path = "checks_tests.rs"]
mod tests;
