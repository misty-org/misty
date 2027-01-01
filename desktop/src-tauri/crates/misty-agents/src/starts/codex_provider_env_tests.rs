use super::*;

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
