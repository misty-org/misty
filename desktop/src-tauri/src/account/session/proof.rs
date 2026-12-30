use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(not(test))]
use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine as _};
use misty_core::auth::{ProofKey, Request};
use reqwest::header::{HeaderMap, HeaderValue, WWW_AUTHENTICATE};
#[cfg(not(test))]
use zeroize::Zeroizing;

#[cfg(not(test))]
const SERVICE: &str = "com.mistysys.desktop";
const CLIENT: &str = "app";
const MOST_NONCE: usize = 64;

static KEYS: OnceLock<Mutex<HashMap<String, Arc<ProofKey>>>> = OnceLock::new();

fn keys() -> &'static Mutex<HashMap<String, Arc<ProofKey>>> {
    KEYS.get_or_init(Default::default)
}

fn scope(url: &url::Url) -> String {
    format!("{}\n{CLIENT}", url.origin().ascii_serialization())
}

#[cfg(not(test))]
fn kept(scope: &str) -> Result<ProofKey, String> {
    let scope = &format!("session-proof/{scope}");
    if let Some(saved) =
        super::credential_io(|| misty_core::storage::keychain::load(SERVICE, scope))?
    {
        let saved = Zeroizing::new(saved);
        let secret = Zeroizing::new(
            STANDARD_NO_PAD
                .decode(saved.as_bytes())
                .map_err(|_| misty_core::auth::KeyError::Damaged.to_string())?,
        );
        if let Ok(key) = ProofKey::from_secret(&secret) {
            return Ok(key);
        }
    }
    let key = ProofKey::generate().map_err(|error| error.to_string())?;
    let encoded = Zeroizing::new(STANDARD_NO_PAD.encode(key.secret().as_slice()));
    super::credential_io(|| misty_core::storage::keychain::store(SERVICE, scope, &encoded))?;
    Ok(key)
}

#[cfg(test)]
fn kept(_scope: &str) -> Result<ProofKey, String> {
    ProofKey::generate().map_err(|error| error.to_string())
}

pub(crate) fn key_for(url: &url::Url) -> Result<Arc<ProofKey>, String> {
    let scope = scope(url);
    let mut held = keys()
        .lock()
        .map_err(|_| "This device's sign-in key is busy.")?;
    if let Some(key) = held.get(&scope) {
        return Ok(key.clone());
    }
    let key = Arc::new(kept(&scope)?);
    held.insert(scope, key.clone());
    Ok(key)
}

pub(crate) fn proof(
    url: &url::Url,
    method: &reqwest::Method,
    access: Option<&str>,
    nonce: Option<&str>,
) -> Result<HeaderValue, String> {
    let key = key_for(url)?;
    let signed = key
        .proof(&Request {
            method: method.as_str(),
            url: url.as_str(),
            access_token: access,
            nonce,
            issued_at: super::now(),
        })
        .map_err(|error| error.to_string())?;
    let mut value = HeaderValue::from_str(&signed).map_err(|_| "Could not sign the request.")?;
    value.set_sensitive(true);
    Ok(value)
}

/// Signs a request to another of the person's devices. `args` are the exact bytes it is sent with.
pub(crate) fn host_proof(
    url: &url::Url,
    request_id: &str,
    target_device_id: &str,
    op: &str,
    args: &[u8],
) -> Result<String, String> {
    key_for(url)?
        .host_proof(&misty_core::auth::HostRequest {
            request_id,
            target_device_id,
            op,
            args,
            issued_at: super::now(),
        })
        .map_err(|error| error.to_string())
}

pub(crate) fn nonce_in(headers: &HeaderMap) -> Option<String> {
    headers
        .get(misty_core::auth::NONCE_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|nonce| {
            !nonce.is_empty()
                && nonce.len() <= MOST_NONCE
                && nonce.bytes().all(|byte| byte.is_ascii_graphic())
        })
        .map(str::to_owned)
}

pub(crate) fn wants_nonce(status: u16, headers: &HeaderMap) -> bool {
    status == 401
        && headers
            .get_all(WWW_AUTHENTICATE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .any(misty_core::auth::wants_nonce)
}
