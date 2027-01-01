//! Resolve provider-scoped environment variables for GUI-launched Codex.
//!
//! Finder/Dock launches do not necessarily inherit the user's interactive
//! shell environment. Codex providers name their credential variable through
//! `model_providers.*.env_key`; resolve only those validated names and inject
//! missing values into the Codex child process.

#[cfg(test)]
pub(crate) use misty_agents::starts::codex_provider_env::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::shell_env::{env_has_non_empty_value, is_valid_env_name};
    use tokio::process::Command;

    #[test]
    fn shell_credentials_never_replace_explicit_child_env() {
        let mut command = Command::new("codex");
        command.env("MISTY_TEST_CHANNEL_KEY", "channel-key");
        assert!(env_has_non_empty_value(&command, "MISTY_TEST_CHANNEL_KEY"));
        command.env_remove("MISTY_TEST_CHANNEL_KEY");
        assert!(env_has_non_empty_value(&command, "MISTY_TEST_CHANNEL_KEY"));
    }

    #[test]
    fn collects_only_valid_provider_env_keys() {
        let keys = collect_env_keys(
            r#"
[model_providers.a]
env_key = "OPENAI_API_KEY"
[model_providers.b]
env_key = "TEAM_OPENAI_KEY"
[model_providers.c]
env_key = "bad-name"
"#,
        );
        assert_eq!(
            keys.into_iter().collect::<Vec<_>>(),
            ["OPENAI_API_KEY", "TEAM_OPENAI_KEY"]
        );
    }

    #[test]
    fn rejects_injection_like_names() {
        assert!(!is_valid_env_name("OPENAI_API_KEY; touch /tmp/pwned"));
        assert!(!is_valid_env_name("1INVALID"));
        assert!(is_valid_env_name("CUSTOM_RELAY_TOKEN"));
    }
}
