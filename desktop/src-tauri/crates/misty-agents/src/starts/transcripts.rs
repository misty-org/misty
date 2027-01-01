use std::path::{Path, PathBuf};

pub struct ChatStore {
    pub path: PathBuf,
    pub only_jsonl: bool,
}

pub fn store(path: PathBuf) -> ChatStore {
    ChatStore {
        path,
        only_jsonl: false,
    }
}

pub fn chat_stores() -> Vec<ChatStore> {
    let claude = crate::starts::config::support::claude_home();
    let codex = crate::starts::config::support::codex_home();
    let mut stores = vec![
        ChatStore {
            path: claude.join("projects"),
            only_jsonl: true,
        },
        store(claude.join("history.jsonl")),
        store(codex.join("sessions")),
        store(codex.join("archived_sessions")),
        store(codex.join("history.jsonl")),
        store(super::agy::agy_home()),
    ];
    stores.push(store(super::engine_home(None, ".grok").join("sessions")));
    stores.push(store(super::engine_home(None, ".gemini").join("tmp")));
    stores
}

pub fn is_file(store: &ChatStore) -> bool {
    store.path.extension().is_some_and(|ext| ext == "jsonl")
}

pub fn rule_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let bytes = text.as_bytes();
    if bytes.len() > 1 && bytes[1] == b':' {
        return format!("//{}{}", text[..1].to_ascii_lowercase(), &text[2..]);
    }
    format!("/{text}")
}

pub fn tool_read_rules(absolute: impl Fn(&Path) -> String) -> Vec<String> {
    chat_stores()
        .iter()
        .map(|store| {
            let path = absolute(&store.path);
            if is_file(store) {
                format!("Read({path})")
            } else if store.only_jsonl {
                format!("Read({path}/**/*.jsonl)")
            } else {
                format!("Read({path}/**)")
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "transcripts_tests.rs"]
mod tests;
