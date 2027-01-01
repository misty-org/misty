use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::docs::model::ModelError;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct NodeId(u128);

impl NodeId {
    pub fn new(value: u128) -> Result<Self, ModelError> {
        if value == 0 {
            return Err(ModelError::ZeroNodeId);
        }
        Ok(Self(value))
    }

    pub fn from_parts(namespace: u64, counter: u64) -> Result<Self, ModelError> {
        Self::new((u128::from(namespace) << 64) | u128::from(counter))
    }

    #[must_use]
    pub const fn as_u128(self) -> u128 {
        self.0
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:032x}", self.0)
    }
}

impl FromStr for NodeId {
    type Err = ModelError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.len() != 32
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(ModelError::InvalidNodeId);
        }

        let parsed = u128::from_str_radix(value, 16).map_err(|_| ModelError::InvalidNodeId)?;
        Self::new(parsed)
    }
}

impl Serialize for NodeId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for NodeId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        value.parse().map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug)]
pub struct IdGenerator {
    namespace: u64,
    next_counter: u64,
}

impl IdGenerator {
    #[must_use]
    pub const fn new(namespace: u64) -> Self {
        Self {
            namespace,
            next_counter: 1,
        }
    }

    pub fn next_id(&mut self) -> Result<NodeId, ModelError> {
        if self.next_counter == u64::MAX {
            return Err(ModelError::IdSpaceExhausted);
        }

        let id = NodeId::from_parts(self.namespace, self.next_counter)?;
        self.next_counter += 1;
        Ok(id)
    }

    #[must_use]
    pub const fn namespace(&self) -> u64 {
        self.namespace
    }

    #[must_use]
    pub const fn next_counter(&self) -> u64 {
        self.next_counter
    }

    pub const fn reserve_through(&mut self, counter: u64) {
        let next = counter.saturating_add(1);
        if next > self.next_counter {
            self.next_counter = next;
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct IdSpace(u64);

const ODD_MULTIPLIER: u64 = 0x9E37_79B9_7F4A_7C15;

impl IdSpace {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn of_document(document_id: NodeId) -> Self {
        Self((document_id.as_u128() >> 64) as u64)
    }

    #[must_use]
    pub const fn local(base: Self) -> Self {
        Self(base.0 ^ ODD_MULTIPLIER)
    }

    #[must_use]
    pub const fn holds(self, id: NodeId) -> bool {
        ((id.as_u128() >> 64) as u64) == self.0
    }
}
