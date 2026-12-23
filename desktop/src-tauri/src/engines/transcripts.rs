use std::path::{Path, PathBuf};

pub(crate) struct ChatStore {
    pub path: PathBuf,
    pub only_jsonl: bool,
}

fn store(path: PathBuf) -> ChatStore {
    ChatStore {
        path,
        only_jsonl: false,
    }
}

pub(crate) fn chat_stores() -> Vec<ChatStore> {
    let claude = crate::config::support::claude_home();
    let codex = crate::config::support::codex_home();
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

pub(crate) fn is_file(store: &ChatStore) -> bool {
    store.path.extension().is_some_and(|ext| ext == "jsonl")
}

pub(crate) fn rule_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let bytes = text.as_bytes();
    if bytes.len() > 1 && bytes[1] == b':' {
        return format!("//{}{}", text[..1].to_ascii_lowercase(), &text[2..]);
    }
    format!("/{text}")
}

pub(crate) fn tool_read_rules(absolute: impl Fn(&Path) -> String) -> Vec<String> {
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
mod tests {
    use super::*;

    #[test]
    fn every_engine_with_history_has_its_store_listed() {
        let stores: Vec<String> = chat_stores()
            .iter()
            .map(|store| store.path.to_string_lossy().replace('\\', "/"))
            .collect();
        for part in [
            "/projects",
            "/sessions",
            "/archived_sessions",
            ".grok/sessions",
            ".gemini/tmp",
            "history.jsonl",
            "antigravity-cli",
        ] {
            assert!(stores.iter().any(|path| path.contains(part)), "{part}");
        }
    }

    #[test]
    fn claude_memory_stays_readable_beside_its_transcripts() {
        let rules = tool_read_rules(rule_path);
        assert!(rules
            .iter()
            .any(|rule| rule.ends_with("/projects/**/*.jsonl)")));
        assert!(rules.iter().all(|rule| rule.starts_with("Read(//")));
    }

    #[test]
    fn windows_paths_take_claude_codes_absolute_form() {
        assert_eq!(
            rule_path(Path::new("C:\\Users\\ana\\.claude")),
            "//c/Users/ana/.claude"
        );
        assert_eq!(
            rule_path(Path::new("/Users/ana/.claude")),
            "//Users/ana/.claude"
        );
    }
}
