// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SourceId(pub String);

impl SourceId {
    pub fn new() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }
}

impl Default for SourceId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for SourceId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Folder,
    Volume,
    Network,
    Bucket,
    CloudDrive,
}

impl SourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Folder => "folder",
            Self::Volume => "volume",
            Self::Network => "network",
            Self::Bucket => "bucket",
            Self::CloudDrive => "cloud_drive",
        }
    }

    pub fn parse(text: &str) -> Self {
        match text {
            "volume" => Self::Volume,
            "network" => Self::Network,
            "bucket" => Self::Bucket,
            "cloud_drive" => Self::CloudDrive,
            _ => Self::Folder,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Live,
    Degraded,
    Lost,
}

impl Availability {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Degraded => "degraded",
            Self::Lost => "lost",
        }
    }

    pub fn parse(text: &str) -> Self {
        match text {
            "degraded" => Self::Degraded,
            "lost" => Self::Lost,
            _ => Self::Live,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Origin {
    Local {
        path: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        volume: Option<String>,
    },
    Cloud {
        service: String,
        account: String,
        root: String,
        #[serde(default)]
        options: std::collections::BTreeMap<String, String>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: SourceId,
    pub kind: SourceKind,
    pub name: String,
    pub origin: Origin,
    pub contents: bool,
    #[serde(default)]
    pub versions: bool,
    pub availability: Availability,
    pub created_at: i64,
    pub indexed_at: Option<i64>,
    pub records: u64,
    pub bytes: u64,
}

impl Source {
    pub fn local_root(&self) -> Option<&std::path::Path> {
        match &self.origin {
            Origin::Local { path, .. } => Some(path),
            _ => None,
        }
    }
}
