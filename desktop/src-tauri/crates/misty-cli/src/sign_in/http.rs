use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

use anyhow::{bail, Context, Result};
use serde_json::Value;

pub(crate) struct Reply {
    pub(crate) status: u16,
    headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

impl Reply {
    pub(super) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

pub(super) enum Answer {
    Approved(Value),
    Refused,
    Expired,
}

fn quoted(value: &str) -> Result<String> {
    if value.chars().any(char::is_control) {
        bail!("a request value holds a control character");
    }
    Ok(serde_json::to_string(value)?)
}

pub(crate) fn config(url: &str, headers: &[(&str, &str)]) -> Result<String> {
    let mut config = format!("url = {}\n", quoted(url)?);
    for (name, value) in headers {
        config.push_str(&format!(
            "header = {}\n",
            quoted(&format!("{name}: {value}"))?
        ));
    }
    Ok(config)
}

pub(crate) fn method_and_body(method: &str, body: Option<&Value>) -> Result<String> {
    let mut config = format!("request = {}\n", quoted(method)?);
    if let Some(body) = body {
        config.push_str("header = \"Content-Type: application/json\"\n");
        config.push_str(&format!("data = {}\n", quoted(&body.to_string())?));
    }
    Ok(config)
}

fn spawn(arguments: &[&str], config: &str) -> Result<std::process::Child> {
    let mut child = Command::new("curl")
        .args(arguments)
        .args(["--config", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("install curl to sign in")?;
    child
        .stdin
        .take()
        .context("could not open curl's input")?
        .write_all(config.as_bytes())?;
    Ok(child)
}

pub(crate) fn failure(stderr: &[u8]) -> String {
    String::from_utf8_lossy(stderr)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("no answer")
        .chars()
        .filter(|character| !character.is_control())
        .collect()
}

pub(super) fn request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&Value>,
) -> Result<Reply> {
    let config = config(url, headers)? + &method_and_body(method, body)?;
    let child = spawn(
        &["--silent", "--show-error", "--include", "--max-time", "30"],
        &config,
    )?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        bail!("could not reach {url}: {}", failure(&output.stderr));
    }
    parse_reply(&output.stdout)
}

pub(crate) fn parse_reply(output: &[u8]) -> Result<Reply> {
    let mut rest = output;
    loop {
        let end = rest
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .map(|at| (at, 4))
            .or_else(|| {
                rest.windows(2)
                    .position(|window| window == b"\n\n")
                    .map(|at| (at, 2))
            })
            .context("the server's answer had no headers")?;
        let block = String::from_utf8_lossy(&rest[..end.0]).into_owned();
        rest = &rest[end.0 + end.1..];
        if rest.starts_with(b"HTTP/") {
            continue;
        }
        let mut lines = block.lines();
        let status = lines
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse::<u16>().ok())
            .context("the server's answer had no status")?;
        let headers = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
            .collect();
        return Ok(Reply {
            status,
            headers,
            body: rest.to_vec(),
        });
    }
}

pub(super) fn wait(url: &str, seconds: u64) -> Result<Answer> {
    let config = config(url, &[("Accept", "text/event-stream")])?;
    let limit = seconds.to_string();
    let mut child = spawn(
        &[
            "--silent",
            "--show-error",
            "--fail",
            "--no-buffer",
            "--max-time",
            &limit,
        ],
        &config,
    )?;
    let stdout = child
        .stdout
        .take()
        .context("could not read curl's output")?;
    let answer = read_answer(BufReader::new(stdout));
    let _ = child.kill();
    let output = child.wait_with_output()?;
    match answer? {
        Some(answer) => Ok(answer),
        None if !output.status.success() => {
            bail!("the wait for approval ended: {}", failure(&output.stderr))
        }
        None => bail!("the server closed the wait without an answer; run misty login again"),
    }
}

fn finish(event: &mut String, data: &mut String) -> Result<Option<Answer>> {
    let answer = match event.as_str() {
        "approved" => Some(Answer::Approved(
            serde_json::from_str(data).context("the approval was not JSON")?,
        )),
        "refused" => Some(Answer::Refused),
        "expired" => Some(Answer::Expired),
        _ => None,
    };
    event.clear();
    data.clear();
    Ok(answer)
}

pub(super) fn read_answer(reader: impl BufRead) -> Result<Option<Answer>> {
    let (mut event, mut data) = (String::new(), String::new());
    for line in reader.lines() {
        let line = line?;
        let line = line.strip_suffix('\r').unwrap_or(&line);
        if line.is_empty() {
            if let Some(answer) = finish(&mut event, &mut data)? {
                return Ok(Some(answer));
            }
            continue;
        }
        if line.starts_with(':') {
            continue;
        }
        let (field, value) = line
            .split_once(':')
            .map(|(field, value)| (field, value.strip_prefix(' ').unwrap_or(value)))
            .unwrap_or((line, ""));
        match field {
            "event" => value.clone_into(&mut event),
            "data" => {
                if !data.is_empty() {
                    data.push('\n');
                }
                data.push_str(value);
            }
            _ => {}
        }
    }
    finish(&mut event, &mut data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curl_configs_quote_every_value() {
        let written = config("http://127.0.0.1:9/v1", &[("Accept", "text/event-stream")]).unwrap();
        assert_eq!(
            written,
            "url = \"http://127.0.0.1:9/v1\"\nheader = \"Accept: text/event-stream\"\n"
        );
        assert!(config("http://127.0.0.1:9/\n", &[]).is_err());
        assert!(config("http://127.0.0.1:9/", &[("X", "a\rb")]).is_err());
        assert_eq!(
            failure(b"\n  curl: (7) Failed to connect\x07\nmore"),
            "curl: (7) Failed to connect"
        );
        assert_eq!(failure(b""), "no answer");
    }
}
