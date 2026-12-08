use base64::{engine::general_purpose::STANDARD, Engine as _};
use rand::Rng;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::seal::{open_blob, seal_blob, KeyRing, ProjectKey};

pub const MEMORY_LABEL: &str = "misty memory";
pub const PROJECT_MEMORY_LABEL: &str = "misty project memory";
const MAX_PLAIN: usize = 192 * 1024;

#[derive(Deserialize)]
struct SealedFile {
    person: String,
    name: String,
    sealed: String,
    version: i64,
    #[serde(default)]
    updated_by: String,
    #[serde(default)]
    updated_at: String,
}

#[derive(Deserialize)]
struct Listed {
    #[serde(default)]
    files: Vec<SealedFile>,
}

#[derive(Serialize, Deserialize)]
struct Plain {
    topic: String,
    content: String,
    #[serde(default)]
    person_name: String,
}

#[derive(Clone, Debug)]
pub struct OpenedFile {
    pub person: String,
    pub slot: String,
    pub version: i64,
    pub topic: String,
    pub content: String,
    pub person_name: String,
    pub updated_by: String,
    pub updated_at: String,
}

pub enum MemoryError {
    Stale,
    Failed(String),
}

fn agent_segment(agent: &str) -> &str {
    if agent.is_empty() {
        "project"
    } else {
        agent
    }
}

fn label(agent: &str) -> &'static str {
    if agent.is_empty() {
        PROJECT_MEMORY_LABEL
    } else {
        MEMORY_LABEL
    }
}

fn context(agent: &str, person: &str, slot: &str) -> Vec<u8> {
    format!("{}\n{person}\n{slot}", agent_segment(agent)).into_bytes()
}

fn base(project: &str, agent: &str) -> String {
    let segment = crate::server_api::segment;
    format!("/projects/{}/memory/{}", segment(project), segment(agent_segment(agent)))
}

pub fn new_slot() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

#[allow(clippy::too_many_arguments)]
pub fn seal_file(key: &ProjectKey, project: &str, agent: &str, person: &str, slot: &str, topic: &str, content: &str, person_name: &str) -> Result<Vec<u8>, String> {
    let plain = serde_json::to_vec(&Plain { topic: topic.into(), content: content.into(), person_name: person_name.into() })
        .map_err(|error| error.to_string())?;
    if plain.len() > MAX_PLAIN {
        return Err("That memory is too long to keep.".into());
    }
    if agent == "project" {
        return Err("That memory isn't available.".into());
    }
    seal_blob(key, label(agent), project, &context(agent, person, slot), &plain).map_err(|error| error.to_string())
}

pub fn open_file(keys: &impl KeyRing, project: &str, agent: &str, person: &str, slot: &str, sealed: &[u8]) -> Option<(String, String, String)> {
    if agent == "project" {
        return None;
    }
    let plain = open_blob(keys, label(agent), project, &context(agent, person, slot), sealed).ok()?;
    let plain: Plain = serde_json::from_slice(&plain).ok()?;
    Some((plain.topic, plain.content, plain.person_name))
}

fn ring(project: &str) -> Result<super::vault::EpochKeys, String> {
    super::service::sync_project_keys(project)?;
    super::service::project_key_ring(project)
}

async fn keys_for(project: &str) -> Result<super::vault::EpochKeys, String> {
    let project = project.to_owned();
    tokio::task::spawn_blocking(move || ring(&project)).await.map_err(|error| error.to_string())?
}

pub async fn list(project: &str, agent: &str) -> Result<Vec<OpenedFile>, String> {
    let server = crate::server_api::active()?;
    let listed: Listed = server.json(Method::GET, &base(project, agent), None).await.map_err(String::from)?;
    let keys = keys_for(project).await?;
    Ok(listed
        .files
        .into_iter()
        .filter_map(|file| {
            let sealed = STANDARD.decode(&file.sealed).ok()?;
            let (topic, content, person_name) = open_file(&keys, project, agent, &file.person, &file.name, &sealed)?;
            Some(OpenedFile {
                person: file.person,
                slot: file.name,
                version: file.version,
                topic,
                content,
                person_name,
                updated_by: file.updated_by,
                updated_at: file.updated_at,
            })
        })
        .collect())
}

#[allow(clippy::too_many_arguments)]
pub async fn put(project: &str, agent: &str, person: &str, slot: &str, topic: &str, content: &str, person_name: &str, base_version: i64) -> Result<(), MemoryError> {
    let server = crate::server_api::active().map_err(|error| MemoryError::Failed(error.to_string()))?;
    let keys = keys_for(project).await.map_err(MemoryError::Failed)?;
    let key = keys.newest().ok_or_else(|| MemoryError::Failed("This computer has no key for the Project yet.".into()))?;
    let sealed = seal_file(&key, project, agent, person, slot, topic, content, person_name).map_err(MemoryError::Failed)?;
    let segment = crate::server_api::segment;
    let path = format!("{}/{}/{}", base(project, agent), segment(person), segment(slot));
    match server
        .send(Method::PUT, &path, Some(json!({ "sealed": STANDARD.encode(sealed), "base_version": base_version })))
        .await
    {
        Ok(()) => Ok(()),
        Err(error) if error.status == 409 => Err(MemoryError::Stale),
        Err(error) => Err(MemoryError::Failed(error.message)),
    }
}

pub async fn remove(project: &str, agent: &str, person: &str, slot: &str, version: i64) -> Result<(), MemoryError> {
    let server = crate::server_api::active().map_err(|error| MemoryError::Failed(error.to_string()))?;
    let segment = crate::server_api::segment;
    let path = format!("{}/{}/{}?version={version}", base(project, agent), segment(person), segment(slot));
    match server.send(Method::DELETE, &path, None).await {
        Ok(()) => Ok(()),
        Err(error) if error.status == 404 => Ok(()),
        Err(error) if error.status == 409 => Err(MemoryError::Stale),
        Err(error) => Err(MemoryError::Failed(error.message)),
    }
}

#[derive(Serialize)]
pub struct MemoryFileView {
    person: String,
    person_name: String,
    slot: String,
    name: String,
    content: String,
    version: i64,
    updated_at: String,
    updated_by: String,
}

fn person_window(webview: &tauri::Webview) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only Misty's own windows can do that.".into())
    }
}

fn safe(id: &str) -> bool {
    id.len() <= 128 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[tauri::command]
pub async fn project_memory_list(webview: tauri::Webview, project_id: String, agent_id: Option<String>) -> Result<Vec<MemoryFileView>, String> {
    person_window(&webview)?;
    let agent = agent_id.unwrap_or_default();
    if project_id.is_empty() || !safe(&project_id) || !safe(&agent) {
        return Err("That memory isn't available.".into());
    }
    Ok(list(&project_id, &agent)
        .await?
        .into_iter()
        .map(|file| MemoryFileView {
            person: file.person,
            person_name: file.person_name,
            slot: file.slot,
            name: file.topic,
            content: file.content,
            version: file.version,
            updated_at: file.updated_at,
            updated_by: file.updated_by,
        })
        .collect())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn project_memory_save(
    webview: tauri::Webview,
    project_id: String,
    agent_id: Option<String>,
    person: String,
    slot: Option<String>,
    name: String,
    content: String,
    person_name: String,
    base_version: i64,
) -> Result<(), String> {
    person_window(&webview)?;
    let agent = agent_id.unwrap_or_default();
    let slot = slot.unwrap_or_else(new_slot);
    let good_slot = slot.len() == 64 && slot.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase());
    if project_id.is_empty() || !safe(&project_id) || !safe(&agent) || person.is_empty() || !safe(&person) || !good_slot || name.trim().is_empty() {
        return Err("That memory isn't available.".into());
    }
    match put(&project_id, &agent, &person, &slot, &name, &content, &person_name, base_version).await {
        Ok(()) => Ok(()),
        Err(MemoryError::Stale) => Err("Someone else changed this memory at the same moment. Open it again.".into()),
        Err(MemoryError::Failed(message)) => Err(message),
    }
}

#[tauri::command]
pub async fn project_memory_delete(
    webview: tauri::Webview,
    project_id: String,
    agent_id: Option<String>,
    person: String,
    slot: String,
    version: i64,
) -> Result<(), String> {
    person_window(&webview)?;
    let agent = agent_id.unwrap_or_default();
    let good_slot = slot.len() == 64 && slot.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase());
    if project_id.is_empty() || !safe(&project_id) || !safe(&agent) || person.is_empty() || !safe(&person) || !good_slot {
        return Err("That memory isn't available.".into());
    }
    match remove(&project_id, &agent, &person, &slot, version).await {
        Ok(()) => Ok(()),
        Err(MemoryError::Stale) => Err("Someone else changed this memory at the same moment. Open it again.".into()),
        Err(MemoryError::Failed(message)) => Err(message),
    }
}

#[tauri::command]
pub async fn project_memory_start(
    webview: tauri::Webview,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    project_id: String,
    agent_id: Option<String>,
    person_name: String,
) -> Result<bool, String> {
    person_window(&webview)?;
    let agent = agent_id.unwrap_or_default();
    crate::engines::agent_memory::start(state.environment.store(), &project_id, &agent, &person_name).await
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Ring(ProjectKey);

    impl KeyRing for Ring {
        fn key(&self, epoch: u64) -> Option<ProjectKey> {
            (epoch == self.0.epoch).then(|| self.0.clone())
        }
    }

    #[test]
    fn a_memory_file_opens_only_in_its_own_folder() {
        let key = ProjectKey::new(2, [9; 32]);
        let slot = new_slot();
        assert_eq!(slot.len(), 64);
        let sealed = seal_file(&key, "p1", "a1", "u1", &slot, "MEMORY.md", "- likes tea", "Ana").unwrap();
        let ring = Ring(key);
        assert_eq!(
            open_file(&ring, "p1", "a1", "u1", &slot, &sealed),
            Some(("MEMORY.md".into(), "- likes tea".into(), "Ana".into()))
        );
        assert!(open_file(&ring, "p1", "a1", "u2", &slot, &sealed).is_none());
        assert!(open_file(&ring, "p1", "a2", "u1", &slot, &sealed).is_none());
        assert!(open_file(&ring, "p1", "a1", "u1", &new_slot(), &sealed).is_none());
        assert!(open_file(&ring, "p2", "a1", "u1", &slot, &sealed).is_none());
        assert!(!String::from_utf8_lossy(&sealed).contains("tea"));
    }

    #[test]
    fn a_project_memory_file_opens_only_as_project_memory_of_its_project() {
        let key = ProjectKey::new(2, [9; 32]);
        let ring = Ring(key.clone());
        let slot = new_slot();
        let sealed = seal_file(&key, "p1", "", "u1", &slot, "MEMORY.md", "- deploys on Fridays", "Ana").unwrap();
        assert_eq!(
            open_file(&ring, "p1", "", "u1", &slot, &sealed),
            Some(("MEMORY.md".into(), "- deploys on Fridays".into(), "Ana".into()))
        );
        assert!(open_file(&ring, "p2", "", "u1", &slot, &sealed).is_none());
        assert!(open_file(&ring, "p1", "a1", "u1", &slot, &sealed).is_none());
        assert!(open_file(&ring, "p1", "project", "u1", &slot, &sealed).is_none());
        assert!(open_file(&ring, "p1", "", "u2", &slot, &sealed).is_none());
        let agents = seal_file(&key, "p1", "a1", "u1", &slot, "MEMORY.md", "- deploys on Fridays", "Ana").unwrap();
        assert!(open_file(&ring, "p1", "", "u1", &slot, &agents).is_none());
        assert!(seal_file(&key, "p1", "project", "u1", &slot, "MEMORY.md", "x", "Ana").is_err());
        assert!(!String::from_utf8_lossy(&sealed).contains("Fridays"));
    }

    #[test]
    fn an_oversized_memory_is_refused() {
        let key = ProjectKey::new(1, [1; 32]);
        assert!(seal_file(&key, "p", "a", "u", &new_slot(), "t", &"x".repeat(MAX_PLAIN), "").is_err());
    }
}
