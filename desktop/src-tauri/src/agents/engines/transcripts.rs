#[cfg(test)]
pub(crate) use misty_agents::starts::transcripts::*;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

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
