use reqwest::Method;
use serde::Deserialize;
use serde_json::json;

const MOST_HANDLE: usize = 32;

#[derive(Clone, Debug, Deserialize)]
pub struct ChannelFile {
    #[serde(default)]
    pub owner_handle: String,
    pub name: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub version: i64,
    #[serde(default)]
    pub updated_by_name: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Deserialize)]
struct Listed {
    #[serde(default)]
    files: Vec<ChannelFile>,
}

pub enum MemoryError {
    Stale,
    Failed(String),
}

pub fn handle_of(username: &str) -> String {
    let mut handle = String::new();
    let mut gap = false;
    for character in username.trim().to_lowercase().chars() {
        if character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_' || character == '-' {
            if gap && !handle.is_empty() {
                handle.push('-');
            }
            gap = false;
            handle.push(character);
        } else {
            gap = true;
        }
    }
    let handle = handle.trim_matches('-');
    let cut: String = handle.chars().take(MOST_HANDLE).collect();
    cut.trim_end_matches('-').to_owned()
}

fn base(space: &str, channel: &str) -> String {
    let segment = crate::server_api::segment;
    format!("/spaces/{}/conversations/{}/memory", segment(space), segment(channel))
}

pub async fn list(space: &str, channel: &str) -> Result<Vec<ChannelFile>, String> {
    let server = crate::server_api::active()?;
    let listed: Listed = server.json(Method::GET, &base(space, channel), None).await.map_err(String::from)?;
    Ok(listed.files)
}

pub async fn put(space: &str, channel: &str, owner: &str, name: &str, content: &str, agent_name: &str, expected: i64) -> Result<(), MemoryError> {
    let server = crate::server_api::active().map_err(MemoryError::Failed)?;
    let body = json!({
        "owner_handle": owner,
        "name": name,
        "content": content,
        "agent_name": agent_name,
        "expected_version": expected,
    });
    match server.send(Method::PUT, &base(space, channel), Some(body)).await {
        Ok(()) => Ok(()),
        Err(error) if error.status == 409 => Err(MemoryError::Stale),
        Err(error) => Err(MemoryError::Failed(error.message)),
    }
}

pub async fn remove(space: &str, channel: &str, owner: &str, name: &str) -> Result<(), MemoryError> {
    let server = crate::server_api::active().map_err(MemoryError::Failed)?;
    let segment = crate::server_api::segment;
    let mut path = format!("{}?name={}", base(space, channel), segment(name));
    if !owner.is_empty() {
        path.push_str(&format!("&owner={}", segment(owner)));
    }
    match server.send(Method::DELETE, &path, None).await {
        Ok(()) => Ok(()),
        Err(error) if error.status == 404 => Ok(()),
        Err(error) if error.status == 409 => Err(MemoryError::Stale),
        Err(error) => Err(MemoryError::Failed(error.message)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handle_is_the_username_as_the_memory_folder_names_it() {
        assert_eq!(handle_of("Ana"), "ana");
        assert_eq!(handle_of("  Ana Lee "), "ana-lee");
        assert_eq!(handle_of("ana.lee"), "ana-lee");
        assert_eq!(handle_of("--x--"), "x");
        assert_eq!(handle_of("!!!"), "");
        assert_eq!(handle_of(&"a".repeat(40)).len(), 32);
    }

    #[test]
    fn a_listed_file_reads_from_the_servers_row() {
        let listed: Listed = serde_json::from_value(json!({
            "files": [{
                "id": "mem_1",
                "space_id": "s",
                "channel_id": "c",
                "owner_handle": "ana",
                "name": "MEMORY.md",
                "path": "memory/ana/MEMORY.md",
                "content": "- likes tea",
                "updated_by": "u1",
                "updated_by_name": "Ana",
                "updated_by_agent": "Scout",
                "version": 3,
                "updated_at": "2026-12-11T00:00:00Z",
            }]
        }))
        .unwrap();
        let file = &listed.files[0];
        assert_eq!((file.owner_handle.as_str(), file.name.as_str(), file.version), ("ana", "MEMORY.md", 3));
        assert_eq!(file.content, "- likes tea");
    }
}
