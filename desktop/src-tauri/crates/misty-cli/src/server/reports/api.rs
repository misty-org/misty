use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use serde_json::Value;

use super::show;
use crate::{
    environment,
    process::CommandSpec,
    server::{dev_port, DEV_DB_HOST},
    sign_in::{http, token_shaped},
    workspace::Workspace,
};

/// Where a deployed server's compose.yml publishes the API on its own machine.
const DEPLOYED_API: &str = "http://127.0.0.1:8081";

/// Runs on the deployed server. It reads the operator token there, from the volume the server's
/// setup publishes it to, and hands it to curl on a pipe, so the token is never on a command
/// line, in a file, in a container's log or on this computer. The rest of the request arrives on
/// standard input. `docker run` would make a missing volume, so it looks first.
const REMOTE: &str = r#"exec 3<&0 </dev/null
docker volume inspect misty_operator_token >/dev/null || exit 90
token=$(docker run --rm --quiet --log-driver none --network none --volume misty_operator_token:/token:ro alpine:3.22.1@sha256:4bcff63911fcb4448bd4fdacec207030997caf25e9bea4045fa6c8c44de311d1 cat /token/token) || exit 91
case $token in
  "" | *[!A-Za-z0-9._~+/=-]*) exit 92 ;;
esac
{ printf "header = \"Authorization: Bearer %s\"\n" "$token"; cat <&3; } | curl --disable --noproxy "*" --silent --show-error --include --max-time 30 --config -"#;

pub(super) enum Server {
    Development {
        url: String,
        token: String,
        directory: PathBuf,
    },
    Deployed {
        host: String,
        directory: PathBuf,
    },
}

impl Server {
    pub(super) fn open(workspace: &Workspace, ssh: Option<&str>) -> Result<Self> {
        if let Some(host) = ssh {
            if !ssh_host(host) {
                bail!("--ssh takes an SSH host, such as misty-vps or root@203.0.113.7");
            }
            return Ok(Self::Deployed {
                host: host.to_owned(),
                directory: here(workspace),
            });
        }
        let token = environment::read(workspace)?
            .remove("MISTY_OPERATOR_TOKEN")
            .map(|token| token.trim().to_owned())
            .filter(|token| !token.is_empty())
            .context(
                "MISTY_OPERATOR_TOKEN is missing: misty dev server up makes it (for a deployed server, add --ssh HOST)",
            )?;
        if !token_shaped(&token) {
            bail!("MISTY_OPERATOR_TOKEN in misty.env isn't a token");
        }
        Ok(Self::Development {
            url: format!(
                "http://{DEV_DB_HOST}:{}",
                dev_port(workspace, "MISTY_HOST_PORT")?
            ),
            token,
            directory: here(workspace),
        })
    }

    pub(super) fn host(&self) -> Option<&str> {
        match self {
            Self::Development { .. } => None,
            Self::Deployed { host, .. } => Some(host),
        }
    }

    pub(super) fn directory(&self) -> &PathBuf {
        match self {
            Self::Development { directory, .. } | Self::Deployed { directory, .. } => directory,
        }
    }

    pub(super) fn call(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
        let reply = http::parse_reply(&self.send(method, path, body)?)?;
        if !reply.ok() {
            bail!(self.refusal(reply.status, &reply.body));
        }
        serde_json::from_slice(&reply.body).context("the server's answer was not JSON")
    }

    fn send(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Vec<u8>> {
        match self {
            Self::Development {
                url,
                token,
                directory,
            } => {
                let bearer = format!("Bearer {token}");
                let config = http::config(
                    &format!("{url}/operator/v1{path}"),
                    &[("Authorization", &bearer)],
                )? + &http::method_and_body(method, body)?;
                let output = curl(&["--noproxy", "*", "--include", "--max-time", "30"])
                    .capture_with_input(directory, config.as_bytes())?;
                if !output.status.success() {
                    bail!(
                        "the development server didn't answer at {url} ({}); start it with misty dev server up",
                        http::failure(&output.stderr)
                    );
                }
                Ok(output.stdout)
            }
            Self::Deployed { host, directory } => {
                let config = http::config(&format!("{DEPLOYED_API}/operator/v1{path}"), &[])?
                    + &http::method_and_body(method, body)?;
                let output = CommandSpec::new("ssh")
                    .args(["-T", "-a", "-x", "-o", "ConnectTimeout=15"])
                    .args(["-o", "LogLevel=ERROR", "--"])
                    .args([host.as_str(), &remote_command()])
                    .capture_with_input(directory, config.as_bytes())?;
                let why = http::failure(&output.stderr);
                match output.status.code() {
                    Some(0) => Ok(output.stdout),
                    Some(255) => bail!("couldn't connect to {host} over SSH: {}", last_line(&output.stderr)),
                    Some(90) => bail!("{host} has no operator token to read ({why}); is the Misty server set up there, and can you use Docker on it?"),
                    Some(91) => bail!("couldn't read the operator token on {host}: {why}"),
                    Some(92) => bail!("the operator token on {host} is empty or damaged; restart the server's stack there"),
                    _ => bail!("the Misty server on {host} didn't answer at {DEPLOYED_API}: {why}"),
                }
            }
        }
    }

    fn refusal(&self, status: u16, body: &[u8]) -> String {
        let code = serde_json::from_slice::<Value>(body)
            .ok()
            .and_then(|body| body["code"].as_str().map(show::line))
            .unwrap_or_default();
        match (status, code.as_str()) {
            (401, _) => match self {
                Self::Development { .. } => "the development server refused the operator token in misty.env; restart it with misty dev server up".to_owned(),
                Self::Deployed { host, .. } => format!("the Misty server on {host} refused its operator token; restart the server's stack there"),
            },
            (404, "not_found") => "there is no such report or file on this server".to_owned(),
            (404, _) => "this server is too old to take reports; update it".to_owned(),
            (409, _) => "that report is already settled".to_owned(),
            (503, "library_direct_transfer_unavailable") => {
                "this server has no file storage set up".to_owned()
            }
            (_, "") => format!("the server refused (HTTP {status})"),
            _ => format!("the server refused (HTTP {status}, {code})"),
        }
    }
}

/// ssh explains itself first and gives its reason last.
fn last_line(stderr: &[u8]) -> String {
    let last = stderr
        .split(|byte| *byte == b'\n')
        .rfind(|line| !line.trim_ascii().is_empty());
    http::failure(last.unwrap_or_default())
}

/// curl taking its request on standard input, without the settings in ~/.curlrc, which could
/// print or log one.
pub(super) fn curl(options: &[&str]) -> CommandSpec {
    CommandSpec::new("curl")
        .arg("--disable")
        .args(options.iter().copied())
        .args(["--silent", "--show-error", "--config", "-"])
}

/// `REMOTE` for the server's login shell; it holds no single quote.
pub(super) fn remote_command() -> String {
    format!("sh -c '{REMOTE}'")
}

fn ssh_host(host: &str) -> bool {
    !host.is_empty()
        && !host.starts_with('-')
        && host.bytes().all(|byte| {
            byte.is_ascii_alphanumeric()
                || matches!(
                    byte,
                    b'.' | b'-' | b'_' | b'@' | b':' | b'[' | b']' | b'%' | b'/'
                )
        })
}

fn here(workspace: &Workspace) -> PathBuf {
    if cfg!(test) {
        return workspace.server.clone();
    }
    PathBuf::from(".")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssh_failures_show_the_reason_it_gives_last() {
        let changed =
            b"@@@@@@\n@ WARNING: HOST KEY CHANGED @\n@@@@@@\nHost key verification failed.\r\n\n";
        assert_eq!(last_line(changed), "Host key verification failed.");
        assert_eq!(last_line(b""), "no answer");
    }
}
