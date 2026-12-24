//! Signs the phone in to a Misty server and makes its requests.
//!
//! The app names a path and gets an answer. Everything that proves who is asking stays here: the key,
//! which never leaves the Secure Enclave, and the tokens, which are kept in the keychain. The proofs
//! themselves are the desktop's own, from its `session` crate.
//!
//! It also keeps the person's OpenRouter key and asks OpenRouter with it, for AI in code, and signs in to
//! the storage accounts Files opens. Files' zip archives are made and opened here too.

#[cfg(target_os = "android")]
mod android;
mod approval;
mod archive;
mod code_ai;
mod device;
mod keychain;
mod keys;
mod phone;
mod storage;
#[cfg(test)]
mod tests;
mod tokens;
mod transport;

use serde_json::{json, Value};

/// Why a request got no answer from the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Problem {
    /// Nothing answered.
    Unreachable,
    /// The app gave up on it.
    Aborted,
    /// The keychain can't be read, as before the phone's first unlock. Nobody is signed out for it.
    Locked,
    /// The app asked for something that can't be sent.
    Invalid(&'static str),
}

impl Problem {
    pub(crate) fn told(&self) -> Value {
        let (error, detail) = match self {
            Self::Unreachable => ("unreachable", ""),
            Self::Aborted => ("aborted", ""),
            Self::Locked => ("locked", ""),
            Self::Invalid(detail) => ("invalid", *detail),
        };
        json!({ "error": error, "detail": detail })
    }
}
