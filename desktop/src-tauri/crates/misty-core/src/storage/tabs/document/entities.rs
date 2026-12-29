use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::storage::tabs::Result;

pub type Fields = BTreeMap<String, Value>;

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    OpenTab,
}

pub fn validate(kind: Kind, _fields: &Fields) -> Result<()> {
    match kind {
        Kind::OpenTab => Ok(()),
    }
}
