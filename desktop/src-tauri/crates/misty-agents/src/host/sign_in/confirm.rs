//! Has one of the account's trusted devices confirm this computer. Until then the server lets it read nothing.

use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD_NO_PAD;
use base64::Engine as _;
use misty_core::auth::ProofKey;
use serde_json::{json, Value};

use super::code::{said, text_of, Tokens, UNREADABLE};
use super::owner_session::{read_json, Caller};
use crate::host::remote::realtime::{refreshed, Failure, Vault};
use crate::host::remote::remote_control::AGENT_CONTROL_KEY_SERVICE;

const CURRENT: &str = "/me/device-confirmations/current";
const LOOK_AGAIN: Duration = Duration::from_secs(3);
/// The server ends a code after 15 minutes.
const MOST_WAIT: Duration = Duration::from_secs(16 * 60);

/// The two keys that say which computer this is. The desktop app keeps its own the same way.
pub(super) struct Keys {
    present: ProofKey,
    background: ProofKey,
}

fn slot(account: &str, device_id: &str, which: &str) -> String {
    format!("agent-control/{account}:{device_id}:{which}")
}

impl Keys {
    /// The keys this computer had on the account before, or new ones.
    pub(super) fn of(vault: &dyn Vault, account: &str, device_id: &str) -> Result<Self, String> {
        let key = |which: &str| -> Result<ProofKey, String> {
            let kept = vault.load(AGENT_CONTROL_KEY_SERVICE, &slot(account, device_id, which))?;
            let Some(kept) = kept else {
                return ProofKey::generate().map_err(|error| error.to_string());
            };
            STANDARD_NO_PAD
                .decode(kept.trim())
                .ok()
                .and_then(|secret| ProofKey::from_secret(&secret).ok())
                .ok_or_else(|| "this computer's keys can't be read".into())
        };
        Ok(Self {
            present: key("user_present")?,
            background: key("background")?,
        })
    }

    pub(super) fn keep(
        &self,
        vault: &dyn Vault,
        account: &str,
        device_id: &str,
    ) -> Result<(), String> {
        for (which, key) in [
            ("user_present", &self.present),
            ("background", &self.background),
        ] {
            vault.store(
                AGENT_CONTROL_KEY_SERVICE,
                &slot(account, device_id, which),
                &STANDARD_NO_PAD.encode(key.secret().as_slice()),
            )?;
        }
        Ok(())
    }
}

pub(super) enum Introduced {
    Confirmed,
    /// The code to type on a device that is trusted already.
    Waiting(String),
    /// The account knows another device by this id, or removed the one it was.
    Taken,
}

/// Asks with the sign-in's own tokens, which last only minutes, and renews them when they end.
async fn ask(
    caller: &Caller,
    tokens: &mut Tokens,
    method: reqwest::Method,
    body: &Value,
) -> Result<reqwest::Response, Failure> {
    let response = caller
        .send(method.clone(), CURRENT, Some(&tokens.access), body)
        .await?;
    if response.status().as_u16() != 401 {
        return Ok(response);
    }
    let renewed = caller
        .send_refresh("/auth/refresh", &tokens.refresh)
        .await?;
    (tokens.access, tokens.refresh) = refreshed(&renewed)?;
    caller
        .send(method, CURRENT, Some(&tokens.access), body)
        .await
}

/// The id of the account that let this computer in.
pub(super) async fn account(caller: &Caller, tokens: &mut Tokens) -> Result<String, String> {
    let response = ask(caller, tokens, reqwest::Method::GET, &Value::Null)
        .await
        .map_err(said)?;
    if !response.status().is_success() {
        return Err(format!(
            "the server didn't say whose account this is ({})",
            response.status()
        ));
    }
    let answer = read_json(response).await.map_err(said)?;
    Ok(text_of(&answer, "user_id")?.to_owned())
}

/// Tells the server which computer this is and the keys it signs with.
pub(super) async fn introduce(
    caller: &Caller,
    tokens: &mut Tokens,
    keys: &Keys,
    device_id: &str,
    name: &str,
) -> Result<Introduced, String> {
    let body = json!({
        "device_id": device_id,
        "name": name,
        "platform": std::env::consts::OS,
        "user_present_jkt": keys.present.thumbprint(),
        "user_present_jwk": keys.present.jwk(),
        "background_jkt": keys.background.thumbprint(),
        "background_jwk": keys.background.jwk(),
    });
    let response = ask(caller, tokens, reqwest::Method::POST, &body)
        .await
        .map_err(said)?;
    let status = response.status();
    let answer = read_json(response).await.unwrap_or_default();
    if status.is_success() {
        if answer["confirmed"] == true {
            return Ok(Introduced::Confirmed);
        }
        return Ok(Introduced::Waiting(
            text_of(&answer, "short_code")?.to_owned(),
        ));
    }
    match answer["code"].as_str() {
        Some("device_mismatch" | "device_revoked") => Ok(Introduced::Taken),
        Some("device_limit_reached") => {
            Err("the account has as many devices as it may; remove one in Misty first".into())
        }
        _ => Err(format!(
            "the server didn't add this computer to the account ({status})"
        )),
    }
}

/// Waits for the answer on the other device. A lost connection is just tried again.
pub(super) async fn wait(caller: &Caller, tokens: &mut Tokens) -> Result<(), String> {
    let deadline = Instant::now() + MOST_WAIT;
    while Instant::now() < deadline {
        tokio::time::sleep(if cfg!(test) {
            Duration::from_millis(10)
        } else {
            LOOK_AGAIN
        })
        .await;
        let response = match ask(caller, tokens, reqwest::Method::GET, &Value::Null).await {
            Ok(response) => response,
            // Refusing a device also ends its session.
            Err(Failure::SignedOut) => return Err(refused()),
            Err(Failure::Server(_) | Failure::Refused(_)) => continue,
        };
        let status = response.status().as_u16();
        if matches!(status, 408 | 429 | 500..=599) {
            continue;
        }
        let answer = read_json(response).await.map_err(said)?;
        if status != 200 {
            return Err(format!("the server ended the sign-in ({status})"));
        }
        if answer["confirmed"] == true {
            return Ok(());
        }
        match answer["confirmation"]["state"].as_str() {
            Some("refused") => return Err(refused()),
            Some("expired") => break,
            Some(_) => {}
            None => return Err(UNREADABLE.into()),
        }
    }
    Err("the code expired before this computer was confirmed; sign in again".into())
}

fn refused() -> String {
    "this computer was refused in Misty".into()
}

/// A device of the account that may not control this computer yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Stranger {
    pub id: String,
    pub name: String,
    pub user_present_jkt: String,
    pub background_jkt: String,
    /// It is the one that confirmed this computer.
    pub confirmed_us: bool,
}

impl Stranger {
    pub(super) fn check_code(&self) -> String {
        check_code(&self.user_present_jkt, &self.background_jkt)
    }
}

/// What a person compares to be sure that two devices mean the same one. It stands for both of the
/// device's keys, so a server that names other keys shows another code. Misty's apps work out the same one.
pub(crate) fn check_code(user_present_jkt: &str, background_jkt: &str) -> String {
    use sha2::{Digest as _, Sha256};
    let text = format!(
        "misty device check v1\n{}\n{}",
        user_present_jkt.trim(),
        background_jkt.trim()
    );
    let start = hex::encode(&Sha256::digest(text.as_bytes())[..8]);
    let groups: Vec<&str> = (0..4).map(|at| &start[at * 4..at * 4 + 4]).collect();
    groups.join(" ")
}

/// The account's confirmed devices that `trusts` doesn't know, the one that confirmed this computer first.
pub(super) fn strangers(
    answer: &Value,
    own: &str,
    trusts: impl Fn(&str, &str) -> bool,
) -> Vec<Stranger> {
    let devices = answer["devices"].as_array().cloned().unwrap_or_default();
    let text = |device: &Value, name: &str| device[name].as_str().unwrap_or("").trim().to_owned();
    let confirmer = devices
        .iter()
        .find(|device| text(device, "id") == own)
        .map(|device| text(device, "confirmed_by_device_id"))
        .unwrap_or_default();
    let mut found: Vec<Stranger> = devices
        .iter()
        .filter(|device| {
            !text(device, "confirmed_at").is_empty() && text(device, "revoked_at").is_empty()
        })
        .map(|device| Stranger {
            id: text(device, "id"),
            name: text(device, "name"),
            user_present_jkt: text(device, "user_present_jkt"),
            background_jkt: text(device, "background_jkt"),
            confirmed_us: text(device, "id") == confirmer,
        })
        .filter(|device| {
            device.id != own
                && !device.user_present_jkt.is_empty()
                && !trusts(&device.id, &device.user_present_jkt)
        })
        .collect();
    found.sort_by_key(|device| !device.confirmed_us);
    found
}

pub(super) type Trust = Arc<crate::host::remote::device_trust::DeviceTrust>;
