// Adapted from T3 Code (MIT, Copyright (c) 2026 T3 Tools Inc.), packages/provider-core/src/server/IdAllocator.ts and packages/contracts/src/orchestrationV2.ts. Changed by Misty.
use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

macro_rules! id_type {
    ($name:ident) => {
        #[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.to_owned())
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }
    };
}

id_type!(ThreadId);
id_type!(TurnId);
id_type!(ItemId);
id_type!(RequestId);
id_type!(CheckpointId);

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "strength", content = "id", rename_all = "snake_case")]
pub enum NativeRef {
    Strong(String),
    Weak(String),
}

impl NativeRef {
    pub fn id(&self) -> &str {
        match self {
            Self::Strong(id) | Self::Weak(id) => id,
        }
    }

    pub fn is_strong(&self) -> bool {
        matches!(self, Self::Strong(_))
    }
}

const MAX_PLAIN_NATIVE: usize = 96;

fn plain_native(native: &str) -> bool {
    !native.is_empty()
        && native.len() <= MAX_PLAIN_NATIVE
        && native
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

pub fn native_key(native: &str) -> String {
    if plain_native(native) {
        return native.to_owned();
    }
    let digest = Sha256::digest(native.as_bytes());
    let mut out = String::with_capacity(33);
    out.push('h');
    for byte in &digest[..16] {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

pub fn derive_item_id(turn: &TurnId, kind: &str, native: Option<&str>, ordinal: u32) -> ItemId {
    match native.filter(|native| !native.is_empty()) {
        Some(native) => ItemId(format!("item:{turn}:{kind}:{}", native_key(native))),
        None => ItemId(format!("item:{turn}:{kind}:#{ordinal}")),
    }
}

pub fn derive_request_id(turn: &TurnId, native: Option<&str>, ordinal: u32) -> RequestId {
    match native.filter(|native| !native.is_empty()) {
        Some(native) => RequestId(format!("request:{turn}:{}", native_key(native))),
        None => RequestId(format!("request:{turn}:#{ordinal}")),
    }
}

#[cfg(test)]
#[path = "ids_tests.rs"]
mod tests;
