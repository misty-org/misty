//! Waits for a signed-in computer to let this phone in. The server holds the request open and answers
//! with the tokens, which are kept here and never passed on.

use crate::{
    tokens::{self, Pair},
    transport::{address, send, Outgoing, Token},
    Problem,
};
use reqwest::Method;
use serde_json::Value;
use std::time::Duration;
use tokio::time::{sleep, timeout, Instant};

/// The server says something at least every 25 seconds.
const SILENCE: Duration = Duration::from_secs(60);
const BEFORE_ASKING_AGAIN: Duration = Duration::from_secs(2);
const LONGEST: usize = 64 << 10;

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Approved { access: String, refresh: String },
    Refused,
    Expired,
}

/// Reads one event, given everything between two empty lines.
fn event(block: &str) -> Option<Event> {
    let mut name = "";
    let mut data = String::new();
    for line in block.lines() {
        if let Some(rest) = line.strip_prefix("event:") {
            name = rest.trim();
        } else if let Some(rest) = line.strip_prefix("data:") {
            data.push_str(rest.trim());
        }
    }
    match name {
        "refused" => Some(Event::Refused),
        "expired" => Some(Event::Expired),
        "approved" => {
            let given: Value = serde_json::from_str(&data).ok()?;
            let text = |name: &str| given[name].as_str().map(str::to_owned);
            Some(Event::Approved {
                access: text("access_token")?,
                refresh: text("refresh_token")?,
            })
        }
        _ => None,
    }
}

/// Takes the first whole event off what has arrived. An event can come in several pieces.
fn first_event(arrived: &mut Vec<u8>) -> Option<Event> {
    while let Some(end) = arrived.windows(2).position(|two| two == b"\n\n") {
        let block: Vec<u8> = arrived.drain(..end + 2).collect();
        if let Some(event) = std::str::from_utf8(&block).ok().and_then(event) {
            return Some(event);
        }
    }
    None
}

/// "approved" with who was let in, "refused" or "expired". A connection that drops, as when the app is left for a while, is
/// made again until the time is up.
pub async fn wait(
    base: &str,
    id: &str,
    seconds: u64,
) -> Result<(&'static str, Option<String>), Problem> {
    let (url, origin) = address(base, &format!("/auth/device/{id}"))?;
    let outgoing = Outgoing {
        method: Method::GET,
        url,
        origin: origin.clone(),
        slot: String::new(),
        body: None,
        extra_headers: Vec::new(),
        token: Token::Neither,
        once: None,
        time: None,
    };
    let over = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < over {
        match listen(&outgoing).await {
            Ok(Some(Event::Approved { access, refresh })) => {
                let pair = Pair::checked(&access, &refresh).ok_or(Problem::Unreachable)?;
                return Ok(("approved", Some(tokens::sign_in(&origin, pair)?)));
            }
            Ok(Some(Event::Refused)) => return Ok(("refused", None)),
            Ok(Some(Event::Expired)) => return Ok(("expired", None)),
            Ok(None) | Err(Problem::Unreachable) => sleep(BEFORE_ASKING_AGAIN).await,
            Err(problem) => return Err(problem),
        }
    }
    Ok(("expired", None))
}

async fn listen(outgoing: &Outgoing) -> Result<Option<Event>, Problem> {
    let mut answer = send(outgoing).await?;
    if answer.status().is_client_error() {
        return Ok(Some(Event::Expired));
    }
    if !answer.status().is_success() {
        return Ok(None);
    }
    let mut arrived = Vec::new();
    loop {
        match timeout(SILENCE, answer.chunk()).await {
            Ok(Ok(Some(piece))) => arrived.extend(piece.iter().filter(|byte| **byte != b'\r')),
            _ => return Ok(None),
        }
        if let Some(event) = first_event(&mut arrived) {
            return Ok(Some(event));
        }
        if arrived.len() > LONGEST {
            return Ok(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_is_read_once_all_of_it_has_come() {
        let mut arrived =
            b": keep-alive\n\nevent: approved\ndata: {\"access_token\":\"a\",".to_vec();
        assert_eq!(first_event(&mut arrived), None);
        arrived.extend(b"\"refresh_token\":\"r\"}\n\n");
        assert_eq!(
            first_event(&mut arrived),
            Some(Event::Approved {
                access: "a".into(),
                refresh: "r".into()
            })
        );
        assert!(arrived.is_empty());
    }

    #[test]
    fn a_refusal_and_an_end_are_told_apart() {
        assert_eq!(event("event: refused\ndata: {}"), Some(Event::Refused));
        assert_eq!(event("event: expired\ndata: {}"), Some(Event::Expired));
        assert_eq!(event("event: approved\ndata: {}"), None);
        assert_eq!(event(": keep-alive"), None);
    }
}
