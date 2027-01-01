#[path = "extension_store.rs"]
pub mod extension_store;
#[path = "extension_skills_ops.rs"]
pub mod skills_ops;

use std::collections::BTreeMap;

use misty_core::storage::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use extension_store::*;
pub use skills_ops::*;

pub const MAX_FILE_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionBindingRecord {
    pub engines: Vec<String>,
    pub bots: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedSkillRecord {
    pub skill_id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub content: String,
    /// `"authored"` | `"local"` | `"npx"` | `"repo"`
    pub source_kind: String,
    pub source_ref: String,
    pub file_path: String,
    pub sha256: String,
    pub locally_edited: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionHubState {
    pub repos: Vec<serde_json::Value>,
    pub installed_ids: Vec<String>,
    pub bindings: BTreeMap<String, ExtensionBindingRecord>,
    #[serde(default)]
    pub managed_skills: Vec<ManagedSkillRecord>,
}
