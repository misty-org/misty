//! The tokens of each account this phone is signed in to. Two accounts can be on one server, so a session is
//! named by its server and its person.

use crate::{keychain, Problem};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashMap, sync::Mutex};

const HELD_AS: &str = "tokens";
const LONGEST: usize = 4096;
/// An access token this close to its end is replaced before it is used.
const NEARLY_OVER_SECS: u64 = 10;

#[derive(Clone, Serialize, Deserialize)]
pub struct Pair {
    pub access: String,
    pub refresh: String,
}

#[derive(Default)]
struct Held {
    /// None until the keychain has been read.
    pairs: Option<HashMap<String, Pair>>,
}

static HELD: Mutex<Option<Held>> = Mutex::new(None);

/// What the session of `person` on a server is kept under. An address has no line breaks.
pub fn slot(origin: &str, person: &str) -> String {
    format!("{origin}\n{person}")
}

/// Earlier versions held one session for each server, under its address alone.
fn named(pairs: HashMap<String, Pair>) -> HashMap<String, Pair> {
    pairs
        .into_iter()
        .filter_map(|(name, pair)| {
            if name.contains('\n') {
                return Some((name, pair));
            }
            let person = pair.person()?;
            Some((slot(&name, &person), pair))
        })
        .collect()
}

fn with<Value>(act: impl FnOnce(&mut HashMap<String, Pair>) -> Value) -> Result<Value, Problem> {
    let mut held = HELD.lock().unwrap_or_else(|held| held.into_inner());
    let held = held.get_or_insert_with(Held::default);
    if held.pairs.is_none() {
        let text = keychain::read(HELD_AS).map_err(|_| Problem::Locked)?;
        held.pairs = Some(
            text.and_then(|text| serde_json::from_str(&text).ok())
                .map(named)
                .unwrap_or_default(),
        );
    }
    let Some(pairs) = held.pairs.as_mut() else {
        return Err(Problem::Locked);
    };
    Ok(act(pairs))
}

fn save(pairs: &HashMap<String, Pair>) {
    let kept = if pairs.is_empty() {
        keychain::delete(HELD_AS)
    } else {
        serde_json::to_string(pairs)
            .map_err(|error| error.to_string())
            .and_then(|text| keychain::write(HELD_AS, &text))
    };
    if let Err(error) = kept {
        eprintln!("misty: {error}");
    }
}

pub fn of(slot: &str) -> Result<Option<Pair>, Problem> {
    with(|pairs| pairs.get(slot).cloned())
}

/// Whether nobody is signed in on this phone.
pub fn none() -> Result<bool, Problem> {
    with(|pairs| pairs.is_empty())
}

/// Keeps what a sign-in gave beside the sessions of anyone else, and says whose it is.
pub fn sign_in(origin: &str, pair: Pair) -> Result<String, Problem> {
    let person = pair.person().ok_or(Problem::Unreachable)?;
    with(|pairs| {
        pairs.insert(slot(origin, &person), pair);
        save(pairs);
    })?;
    Ok(person)
}

/// Keeps what a refresh gave, unless that session was replaced or ended while it was on its way. Someone else signing
/// in or out doesn't count: the server has already dropped the old tokens, so losing these would end the session.
pub fn replace(slot: &str, pair: Pair, used: &str) -> Result<bool, Problem> {
    with(|pairs| {
        if pairs
            .get(slot)
            .is_none_or(|kept| kept.access != used || kept.person() != pair.person())
        {
            return false;
        }
        pairs.insert(slot.to_owned(), pair);
        save(pairs);
        true
    })
}

pub fn forget(slot: &str) -> Result<(), Problem> {
    with(|pairs| {
        if pairs.remove(slot).is_some() {
            save(pairs);
        }
    })
}

/// Forgets a session the server ended, unless its person signed in again meanwhile.
pub fn forget_used(slot: &str, used: &str) -> Result<(), Problem> {
    with(|pairs| {
        if pairs.get(slot).is_some_and(|kept| kept.access == used) {
            pairs.remove(slot);
            save(pairs);
        }
    })
}

pub fn forget_all() {
    let mut held = HELD.lock().unwrap_or_else(|held| held.into_inner());
    let held = held.get_or_insert_with(Held::default);
    held.pairs = None;
    if let Err(error) = keychain::delete(HELD_AS) {
        eprintln!("misty: {error}");
    }
}

fn claims(token: &str) -> Option<Value> {
    if token.len() > LONGEST {
        return None;
    }
    let mut parts = token.split('.');
    let (Some(_), Some(claims), Some(_), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(claims).ok()?).ok()
}

impl Pair {
    /// Two tokens a server sent, if they are what they say and belong to one person.
    pub fn checked(access: &str, refresh: &str) -> Option<Self> {
        let person = |token: &str, kind: &str| {
            let claims = claims(token)?;
            let person = claims["sub"].as_str().filter(|person| !person.is_empty())?;
            (claims["token_use"].as_str() == Some(kind)).then(|| person.to_owned())
        };
        (person(access, "access")? == person(refresh, "refresh")?).then(|| Self {
            access: access.to_owned(),
            refresh: refresh.to_owned(),
        })
    }

    /// Whose they are, as the server's own id for them.
    pub fn person(&self) -> Option<String> {
        claims(&self.access)?["sub"]
            .as_str()
            .filter(|person| !person.is_empty())
            .map(str::to_owned)
    }

    pub fn nearly_over(&self, now: u64) -> bool {
        claims(&self.access)
            .and_then(|claims| claims["exp"].as_u64())
            .is_some_and(|over| over <= now + NEARLY_OVER_SECS)
    }
}

#[cfg(test)]
pub fn made(person: &str, kind: &str, over: u64) -> String {
    let claims = serde_json::json!({ "sub": person, "token_use": kind, "exp": over });
    format!("h.{}.s", URL_SAFE_NO_PAD.encode(claims.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_kept_only_as_a_pair_of_one_person() {
        let (access, refresh) = (made("ana", "access", 100), made("ana", "refresh", 900));
        assert!(Pair::checked(&access, &refresh).is_some());
        assert!(Pair::checked(&refresh, &access).is_none());
        assert!(Pair::checked(&access, &made("theo", "refresh", 900)).is_none());
        assert!(Pair::checked("not a token", &refresh).is_none());
    }

    #[test]
    fn a_session_from_before_accounts_had_names_goes_to_its_person() {
        let old = Pair::checked(&made("ana", "access", 100), &made("ana", "refresh", 900)).unwrap();
        let kept = named(HashMap::from([
            ("https://api.misty.test".to_owned(), old),
            (
                slot("https://api.misty.test", "theo"),
                Pair {
                    access: "a".into(),
                    refresh: "r".into(),
                },
            ),
            (
                "https://broken.test".to_owned(),
                Pair {
                    access: "a".into(),
                    refresh: "r".into(),
                },
            ),
        ]));
        assert_eq!(kept.len(), 2);
        assert!(kept.contains_key("https://api.misty.test\nana"));
        assert!(kept.contains_key("https://api.misty.test\ntheo"));
    }

    #[test]
    fn an_access_token_is_replaced_shortly_before_it_ends() {
        let pair =
            Pair::checked(&made("ana", "access", 100), &made("ana", "refresh", 900)).unwrap();
        assert!(!pair.nearly_over(80));
        assert!(pair.nearly_over(95));
        assert!(pair.nearly_over(200));
    }
}
