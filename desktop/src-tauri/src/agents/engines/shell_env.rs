//! Login-shell environment probing shared by the GUI engines. Only valid variables named by
//! the config are queried, and values never reach the log. Names are passed as separate
//! positional arguments, never spliced into shell code; a probe dropped on timeout is killed.

#[cfg(test)]
pub(crate) use misty_agents::starts::shell_env::*;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use tokio::process::Command;

    #[test]
    fn parses_multiple_framed_values_without_prefix_collisions() {
        let keys = vec!["FOO".to_string(), "FOO2".to_string(), "EMPTY".to_string()];
        let stdout = format!(
            "noise\n{FRAME_START_PREFIX}FOO\none\n{FRAME_END_PREFIX}FOO\n\
             {FRAME_START_PREFIX}FOO2\ntwo\n{FRAME_END_PREFIX}FOO2\n\
             {FRAME_START_PREFIX}EMPTY\n\n{FRAME_END_PREFIX}EMPTY\n"
        );
        let values = parse_framed_values(stdout.as_bytes(), &keys);
        assert_eq!(values.get("FOO").map(String::as_str), Some("one"));
        assert_eq!(values.get("FOO2").map(String::as_str), Some("two"));
        assert!(!values.contains_key("EMPTY"));
    }

    #[test]
    fn rejects_injection_like_names_and_unapproved_shells() {
        assert!(!is_valid_env_name("OPENAI_API_KEY; touch /tmp/pwned"));
        assert!(!is_valid_env_name("1INVALID"));
        assert!(is_valid_env_name("CUSTOM_RELAY_TOKEN"));
        assert!(allowlisted_shell(Path::new("bash")).is_none());
        assert!(allowlisted_shell(Path::new("/bin/sh")).is_none());
    }

    #[test]
    fn explicit_child_values_empty_values_and_removals_are_preserved() {
        let key = "MISTY_TEST_SHELL_ENV_EXPLICIT";
        let mut command = Command::new("engine");
        command.env(key, "channel-key");
        assert!(env_has_non_empty_value(&command, key));
        command.env(key, "");
        assert!(env_has_non_empty_value(&command, key));
        command.env_remove(key);
        assert!(env_has_non_empty_value(&command, key));
    }
}
