use anyhow::{bail, Context, Result};
use clap::Args;
use serde::{Deserialize, Serialize};
use serde_json::json;

pub(crate) mod http;
use http::{Answer, Reply};
#[cfg(test)]
mod tests;

const SERVICE: &str = "misty-session";
const SERVERS: &str = "servers";
const KEYCHAIN: &str = "could not use the system keychain";

#[derive(Debug, Args)]
pub struct Login {
    /// The Misty server to sign in to, such as https://cloud.misty.example.
    #[arg(long)]
    server: String,
}

#[derive(Debug, Args)]
pub struct Logout {
    /// The server to sign out of; needed only while more than one is signed in.
    #[arg(long)]
    server: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Session {
    session_id: String,
    refresh_token: String,
}

/// Without the desktop's keychain there is nowhere to keep a session, and it would be lost without a word.
fn has_keychain() -> Result<()> {
    if cfg!(all(target_os = "linux", not(feature = "linux-keychain"))) {
        bail!("this copy of misty can't use the system keychain; sign this computer in with: misty host sign-in --server <address>");
    }
    Ok(())
}

pub fn login(options: Login) -> Result<()> {
    has_keychain()?;
    let origin = origin(&options.server)?;
    let api = format!("{origin}/v1");
    let previous = stored(&origin)?;
    let reply = http::request(
        "POST",
        &format!("{api}/auth/device"),
        &[],
        Some(&json!({ "name": device_name() })),
    )?;
    if reply.status == 429 {
        bail!("{origin} is limiting sign-ins from here; try again in a few minutes");
    }
    if !reply.ok() {
        bail!("{origin} refused device sign-in (HTTP {})", reply.status);
    }
    let started: serde_json::Value =
        serde_json::from_slice(&reply.body).context("the server's answer was not JSON")?;
    let id = started["id"]
        .as_str()
        .filter(|id| path_segment(id))
        .context("the server's answer had no request id")?;
    let code = started["user_code"]
        .as_str()
        .context("the server's answer had no code")?;
    let link = started["verification_url"].as_str().unwrap_or_default();
    let seconds = started["expires_in"].as_u64().unwrap_or(600).clamp(1, 3600);
    println!("Approve this computer in Misty: open {}", printable(link));
    println!("or enter the code in Misty's Settings › Profile › Sessions.");
    println!();
    println!("  {}", printable(code));
    println!();
    println!("Check that Misty shows the same code. Waiting for you to approve it.");
    match http::wait(&format!("{api}/auth/device/{id}"), seconds + 60)? {
        Answer::Approved(answer) => {
            let session = Session {
                session_id: answer["session_id"]
                    .as_str()
                    .filter(|id| path_segment(id))
                    .context("the approval had no session id")?
                    .to_owned(),
                refresh_token: answer["refresh_token"]
                    .as_str()
                    .filter(|token| token_shaped(token))
                    .context("the approval had no refresh token")?
                    .to_owned(),
            };
            store(&origin, &session)?;
            if let Some(previous) = previous.filter(|old| old.session_id != session.session_id) {
                let _ = end_session(&api, &previous);
            }
            println!("Signed in to {origin}.");
            Ok(())
        }
        Answer::Refused => bail!("the sign-in was refused in Misty"),
        Answer::Expired => {
            bail!("the code expired before it was approved; run misty login again")
        }
    }
}

pub fn logout(options: Logout) -> Result<()> {
    has_keychain()?;
    let origin = match options.server {
        Some(server) => origin(&server)?,
        None => {
            let servers = servers()?;
            match servers.as_slice() {
                [] => bail!("this computer isn't signed in to any Misty server"),
                [only] => only.clone(),
                _ => bail!(
                    "signed in to {}; choose one with --server",
                    servers.join(", ")
                ),
            }
        }
    };
    let entry = entry(&origin)?;
    let secret = match entry.get_password() {
        Ok(secret) => secret,
        Err(keyring::Error::NoEntry) => {
            forget(&origin)?;
            bail!("this computer isn't signed in to {origin}");
        }
        Err(error) => return Err(error).context(KEYCHAIN),
    };
    let api = format!("{origin}/v1");
    match serde_json::from_str::<Session>(&secret).map(|session| end_session(&api, &session)) {
        Ok(Ok(true)) => println!("Signed out of {origin}."),
        Ok(Ok(false)) => println!("The session on {origin} had already ended."),
        Ok(Err(error)) => eprintln!(
            "Couldn't end the session on {origin} ({error:#}); sign it out in Misty under Settings, Account, Devices."
        ),
        Err(_) => eprintln!("The saved session for {origin} was unreadable."),
    }
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => {}
        Err(error) => return Err(error).context(KEYCHAIN),
    }
    forget(&origin)?;
    println!("Removed the session from this computer's keychain.");
    Ok(())
}

fn end_session(api: &str, session: &Session) -> Result<bool> {
    let bearer = format!("Bearer {}", session.refresh_token);
    let refreshed = http::request(
        "POST",
        &format!("{api}/auth/refresh"),
        &[
            ("Authorization", &bearer),
            ("X-Misty-Token-Transport", "bearer"),
        ],
        None,
    )?;
    if matches!(refreshed.status, 401 | 403) {
        return Ok(false);
    }
    let access = access_token(&refreshed)?;
    let bearer = format!("Bearer {access}");
    let reply = http::request(
        "DELETE",
        &format!("{api}/me/sessions/{}", session.session_id),
        &[("Authorization", &bearer)],
        None,
    )?;
    match reply.status {
        200..=299 => Ok(true),
        401 | 404 => Ok(false),
        status => bail!("the server could not sign the session out (HTTP {status})"),
    }
}

fn access_token(reply: &Reply) -> Result<&str> {
    if !reply.ok() {
        bail!(
            "the server could not refresh the session (HTTP {})",
            reply.status
        );
    }
    reply
        .header("X-Misty-Access-Token")
        .filter(|token| token_shaped(token))
        .context("the server's refresh had no access token")
}

fn origin(raw: &str) -> Result<String> {
    let url = url::Url::parse(raw.trim()).with_context(|| {
        format!("{raw} isn't a server address; use one such as https://cloud.misty.example")
    })?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if !(url.scheme() == "https" || (url.scheme() == "http" && local)) {
        bail!("the server address must use https (http only on this computer)");
    }
    if url.host_str().is_none_or(str::is_empty)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !matches!(url.path().trim_end_matches('/'), "" | "/v1")
    {
        bail!("the server address is its origin alone, such as https://cloud.misty.example");
    }
    Ok(url.origin().ascii_serialization())
}

pub(crate) fn path_segment(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        && value != "."
        && value != ".."
}

pub(crate) fn token_shaped(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 8192
        && value
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && !matches!(byte, b'"' | b'\\'))
}

fn printable(value: &str) -> String {
    value
        .chars()
        .filter(|character| !character.is_control())
        .collect()
}

fn device_name() -> String {
    let host = std::process::Command::new("hostname")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .unwrap_or_default();
    let host: String = printable(host.trim().split('.').next().unwrap_or_default())
        .chars()
        .take(64)
        .collect();
    if host.is_empty() {
        "misty-cli".to_owned()
    } else {
        format!("misty-cli on {host}")
    }
}

fn entry(account: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, account).context(KEYCHAIN)
}

fn stored(origin: &str) -> Result<Option<Session>> {
    match entry(origin)?.get_password() {
        Ok(secret) => Ok(serde_json::from_str(&secret).ok()),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(error).context(KEYCHAIN),
    }
}

fn store(origin: &str, session: &Session) -> Result<()> {
    entry(origin)?
        .set_password(&serde_json::to_string(session)?)
        .context(KEYCHAIN)?;
    let mut servers = servers()?;
    if !servers.iter().any(|server| server == origin) {
        servers.push(origin.to_owned());
        servers.sort();
        save_servers(&servers)?;
    }
    Ok(())
}

fn servers() -> Result<Vec<String>> {
    match entry(SERVERS)?.get_password() {
        Ok(list) => Ok(serde_json::from_str(&list).unwrap_or_default()),
        Err(keyring::Error::NoEntry) => Ok(Vec::new()),
        Err(error) => Err(error).context(KEYCHAIN),
    }
}

fn forget(origin: &str) -> Result<()> {
    let mut servers = servers()?;
    servers.retain(|server| server != origin);
    save_servers(&servers)
}

fn save_servers(servers: &[String]) -> Result<()> {
    let entry = entry(SERVERS)?;
    if servers.is_empty() {
        return match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(error).context(KEYCHAIN),
        };
    }
    entry
        .set_password(&serde_json::to_string(servers)?)
        .context(KEYCHAIN)
}
