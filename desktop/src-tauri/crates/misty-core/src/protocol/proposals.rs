//! Host-persisted Skill Store governance mode (`Frozen` / `Supervised` / `Self-evolving`)
//! and real agent-submitted proposals & secret requests (from `proposals.create` / `secrets.request`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::protocol::paths;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkillGovernanceMode {
    Frozen,
    #[default]
    Supervised,
    SelfEvolving,
}

impl SkillGovernanceMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "frozen" => Some(Self::Frozen),
            "supervised" => Some(Self::Supervised),
            "self_evolving" | "self-evolving" => Some(Self::SelfEvolving),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Frozen => "frozen",
            Self::Supervised => "supervised",
            Self::SelfEvolving => "self_evolving",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GovernanceFile {
    mode: SkillGovernanceMode,
}

pub fn governance_path() -> PathBuf {
    paths::misty_root()
        .unwrap_or_else(|| PathBuf::from(".misty"))
        .join("skill_governance.json")
}

pub fn load_skill_governance() -> SkillGovernanceMode {
    std::fs::read_to_string(governance_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<GovernanceFile>(&raw).ok())
        .map(|f| f.mode)
        .unwrap_or(SkillGovernanceMode::Supervised)
}

pub fn save_skill_governance(mode: SkillGovernanceMode) -> Result<(), String> {
    let path = governance_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(&GovernanceFile { mode }).map_err(|e| e.to_string())?;
    write_private_json(&path, &body)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAgentProposal {
    pub id: String,
    pub conversation_id: String,
    #[serde(default)]
    pub bot_id: String,
    pub kind: String,
    pub title: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_preview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<Value>,
    pub status: String,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredSecretRequest {
    pub id: String,
    pub conversation_id: String,
    pub agent_name: String,
    pub secret_name: String,
    pub reason: String,
    #[serde(default)]
    pub allowed_domains: Vec<String>,
    pub status: String,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentProposalsFile {
    #[serde(default)]
    pub proposals: Vec<StoredAgentProposal>,
    #[serde(default)]
    pub secret_requests: Vec<StoredSecretRequest>,
}

pub fn proposals_path() -> PathBuf {
    paths::misty_root()
        .unwrap_or_else(|| PathBuf::from(".misty"))
        .join("agent_proposals.json")
}

pub fn load_proposals_file() -> AgentProposalsFile {
    std::fs::read_to_string(proposals_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<AgentProposalsFile>(&raw).ok())
        .unwrap_or_default()
}

fn save_proposals_file(file: &AgentProposalsFile) -> Result<(), String> {
    let path = proposals_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(file).map_err(|e| e.to_string())?;
    write_private_json(&path, &body)
}

pub fn upsert_proposal(item: StoredAgentProposal) -> Result<(), String> {
    let mut file = load_proposals_file();
    file.proposals.retain(|p| p.id != item.id);
    file.proposals.insert(0, item);
    file.proposals.truncate(200);
    save_proposals_file(&file)
}

pub fn upsert_secret_request(item: StoredSecretRequest) -> Result<(), String> {
    let mut file = load_proposals_file();
    file.secret_requests.retain(|r| r.id != item.id);
    file.secret_requests.insert(0, item);
    file.secret_requests.truncate(200);
    save_proposals_file(&file)
}

pub fn set_proposal_status(id: &str, status: &str) -> Result<bool, String> {
    let mut file = load_proposals_file();
    let mut found = false;
    for item in &mut file.proposals {
        if item.id == id {
            item.status = status.to_owned();
            found = true;
        }
    }
    if found {
        save_proposals_file(&file)?;
    }
    Ok(found)
}

pub fn set_secret_request_status(id: &str, status: &str) -> Result<bool, String> {
    let mut file = load_proposals_file();
    let mut found = false;
    for item in &mut file.secret_requests {
        if item.id == id {
            item.status = status.to_owned();
            found = true;
        }
    }
    if found {
        save_proposals_file(&file)?;
    }
    Ok(found)
}

fn write_private_json(path: &PathBuf, content: &str) -> Result<(), String> {
    std::fs::write(path, content).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}
