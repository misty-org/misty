

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Permission {
    #[serde(rename = "files")]
    Files,
    #[serde(rename = "chat.post")]
    ChatPost,
    #[serde(rename = "rooms")]
    Rooms,
    #[serde(rename = "members")]
    Members,
    #[serde(rename = "calls")]
    Calls,
    #[serde(rename = "agents")]
    Agents,
    #[serde(rename = "local")]
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Tools,
    Text,
    Canvas,
    Scene,
    Image,
    Timeline,
    Pages,
    Table,
    Slides,
    Notebook,
    Records,
    Map,
}

pub fn valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    (2..=63).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

#[cfg(test)]
mod tests {
    


}
