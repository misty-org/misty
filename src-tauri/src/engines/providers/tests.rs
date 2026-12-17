use super::*;

#[test]
fn builtin_providers_cover_all_23_herdr_agents() {
    assert!(BUILTIN_PROVIDERS.len() >= 22);
    for required in [
        "claude",
        "codex",
        "grok",
        "agy",
        "opencode",
        "cursor",
        "kiro",
        "pi",
        "muse",
        "fx",
        "amp",
        "cline",
        "devin",
        "droid",
        "gemini",
        "github-copilot",
        "hermes",
        "kilo",
        "kimi",
        "letta",
        "maki",
        "qodercli",
        "qwen",
    ] {
        assert!(
            BUILTIN_PROVIDERS.iter().any(|spec| spec.id == required),
            "missing provider {required}"
        );
    }
}
