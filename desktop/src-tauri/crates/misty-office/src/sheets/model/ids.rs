use core::fmt;

use serde::de::{self, Deserialize, Deserializer, Visitor};
use serde::ser::{Serialize, Serializer};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(u128);

impl Id {
    pub fn new(value: u128) -> Option<Id> {
        (value != 0).then_some(Id(value))
    }

    pub fn from_parts(namespace: u64, counter: u64) -> Id {
        Id(((namespace as u128) << 64) | (counter as u128))
    }

    pub fn get(self) -> u128 {
        self.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:032x}", self.0)
    }
}

impl fmt::Debug for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({self})")
    }
}

impl Serialize for Id {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&format_args!("{:032x}", self.0))
    }
}

impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Id, D::Error> {
        struct IdVisitor;
        impl Visitor<'_> for IdVisitor {
            type Value = Id;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a 32-character hex string naming a non-zero id")
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<Id, E> {
                let raw = u128::from_str_radix(value, 16)
                    .map_err(|_| E::custom("id is not valid hexadecimal"))?;
                Id::new(raw).ok_or_else(|| E::custom("id must be non-zero"))
            }
        }
        deserializer.deserialize_str(IdVisitor)
    }
}

#[derive(Debug, Clone)]
pub struct IdGenerator {
    namespace: u64,
    counter: u64,
}

impl IdGenerator {
    pub fn new(namespace: u64) -> Self {
        Self {
            namespace,
            counter: 0,
        }
    }

    pub fn next_id(&mut self) -> Id {
        self.counter += 1;
        Id::from_parts(self.namespace, self.counter)
    }
}

macro_rules! id_newtype {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, serde::Serialize, serde::Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub Id);

        impl core::fmt::Display for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

id_newtype!(SheetId);
macro_rules! index_newtype {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(
            Clone,
            Copy,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
            Hash,
            Debug,
            serde::Serialize,
            serde::Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(pub core::num::NonZeroU32);

        impl $name {
            #[must_use]
            pub fn at(index: u32) -> Self {
                Self(
                    core::num::NonZeroU32::new(index + 1)
                        .expect("index + 1 is never zero below u32::MAX"),
                )
            }

            #[must_use]
            pub fn index(self) -> u32 {
                self.0.get() - 1
            }
        }

        impl core::fmt::Display for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                self.0.get().fmt(f)
            }
        }

        impl core::str::FromStr for $name {
            type Err = core::num::ParseIntError;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                text.parse::<core::num::NonZeroU32>().map(Self)
            }
        }
    };
}

index_newtype!(StyleId);
index_newtype!(StringId);
id_newtype!(NumberFormatId);
id_newtype!(DefinedNameId);

#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, serde::Serialize, serde::Deserialize,
)]
#[serde(transparent)]
pub struct FormulaHandle(pub u32);

impl core::fmt::Display for FormulaHandle {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.0.fmt(f)
    }
}

impl core::str::FromStr for FormulaHandle {
    type Err = core::num::ParseIntError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.parse::<u32>().map(Self)
    }
}
