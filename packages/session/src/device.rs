//! What this phone tells a server about itself.

use crate::keychain;
use std::sync::Mutex;

const HELD_AS: &str = "device";
const LONGEST_NAME: usize = 64;

#[derive(Default, Clone)]
pub struct About {
    pub version: String,
    pub name: String,
}

static ABOUT: Mutex<Option<About>> = Mutex::new(None);
static ID: Mutex<Option<String>> = Mutex::new(None);

pub fn set(version: &str, name: &str) {
    let name: String = name
        .chars()
        .filter(|letter| !letter.is_control())
        .take(LONGEST_NAME)
        .collect();
    if let Ok(mut about) = ABOUT.lock() {
        *about = Some(About {
            version: version.to_owned(),
            name: name.trim().to_owned(),
        });
    }
}

pub fn about() -> About {
    ABOUT
        .lock()
        .ok()
        .and_then(|about| about.clone())
        .unwrap_or_default()
}

fn is_id(text: &str) -> bool {
    text.strip_prefix("dev_").is_some_and(|rest| {
        uuid::Uuid::parse_str(rest).is_ok_and(|id| id.hyphenated().to_string() == rest)
    })
}

/// This phone's own id, made the first time it is needed. None while the keychain can't be read.
pub fn id() -> Option<String> {
    let mut held = ID.lock().ok()?;
    if held.is_none() {
        *held = match keychain::read(HELD_AS) {
            Ok(Some(id)) if is_id(&id) => Some(id),
            Ok(_) => made(),
            Err(_) => None,
        };
    }
    held.clone()
}

/// A new id, for when a server knows the old one with another key.
pub fn renew() -> Option<String> {
    let mut held = ID.lock().ok()?;
    let id = made()?;
    *held = Some(id.clone());
    Some(id)
}

fn made() -> Option<String> {
    let id = format!("dev_{}", uuid::Uuid::new_v4().hyphenated());
    keychain::write(HELD_AS, &id).ok().map(|()| id)
}

pub fn forget() {
    if let Ok(mut held) = ID.lock() {
        *held = None;
        let _ = keychain::delete(HELD_AS);
    }
}
