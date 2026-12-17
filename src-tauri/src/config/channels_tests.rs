#![allow(clippy::disallowed_methods, clippy::disallowed_types)]
use super::*;
use serde_json::json;

struct Scratch {
    dir: std::path::PathBuf,
    _home: support::TestHome,
}

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("misty-channels-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let home = support::TestHome::set(&dir);
        secret_store::clear();
        Self { dir, _home: home }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn seed_channel(engine: &str, id: &str, current: Option<&str>, provider: Value) {
    upsert_provider(engine, id, provider).unwrap();
    if let Some(current) = current {
        mutate_section(engine, |section| {
            section.current = Some(current.into());
            Ok(())
        })
        .unwrap();
    }
}

#[test]
fn resolve_provider_env_official_is_empty_and_claude_injects() {
    let _scratch = Scratch::new();
    seed_channel(
        "claude",
        "chan-a",
        Some("chan-a"),
        json!({ "baseUrl": "https://a.example", "apiKey": "sk-a", "model": "m-a" }),
    );
    let env = resolve_provider_env("claude", Some("chan-a")).unwrap();
    assert_eq!(
        env.get("ANTHROPIC_BASE_URL").map(String::as_str),
        Some("https://a.example")
    );
    assert_eq!(
        env.get("ANTHROPIC_AUTH_TOKEN").map(String::as_str),
        Some("sk-a")
    );
    assert_eq!(env.get("ANTHROPIC_MODEL").map(String::as_str), Some("m-a"));
    assert!(resolve_provider_env("claude", Some(LOCAL_PROVIDER_ID))
        .unwrap()
        .is_empty());
    let empty = resolve_provider_env("claude", Some("")).unwrap();
    assert_eq!(
        empty.get("ANTHROPIC_BASE_URL").map(String::as_str),
        Some("https://a.example")
    );
    assert_eq!(
        channel_env("claude")
            .get("ANTHROPIC_AUTH_TOKEN")
            .map(String::as_str),
        Some("sk-a")
    );
}

#[test]
fn keys_never_reach_the_stored_list_or_a_window() {
    let _scratch = Scratch::new();
    seed_channel(
        "claude",
        "chan",
        None,
        json!({
            "name": "Relay",
            "apiKey": "sk-secret",
            "settingsConfig": { "env": {
                "ANTHROPIC_AUTH_TOKEN": "sk-env",
                "ANTHROPIC_BASE_URL": "https://relay.example"
            } },
        }),
    );
    let stored = serde_json::to_string(&read_config().unwrap()).unwrap();
    assert!(!stored.contains("sk-secret") && !stored.contains("sk-env"));
    assert!(stored.contains("https://relay.example"));
    let view = channels_view().unwrap();
    let claude = view.iter().find(|e| e.engine == "claude").unwrap();
    assert!(claude.channels[0].has_key);
    assert!(!serde_json::to_string(&view).unwrap().contains("sk-"));

    upsert_provider(
        "claude",
        "chan",
        json!({ "name": "Renamed", "baseUrl": "https://b.example" }),
    )
    .unwrap();
    let env = resolve_provider_env("claude", Some("chan")).unwrap();
    assert_eq!(
        env.get("ANTHROPIC_AUTH_TOKEN").map(String::as_str),
        Some("sk-env")
    );
    upsert_provider("claude", "chan", json!({ "apiKey": "sk-new" })).unwrap();
    let provider = resolve_provider("claude", Some("chan")).unwrap().unwrap();
    assert_eq!(provider["apiKey"], "sk-new");
    upsert_provider("claude", "chan", json!({ "clearKey": true })).unwrap();
    let view = channels_view().unwrap();
    assert!(!view.iter().find(|e| e.engine == "claude").unwrap().channels[0].has_key);
    delete_provider("claude", "chan").unwrap();
    assert!(load_secrets("claude", "chan").unwrap().is_empty());
}

#[test]
fn gemini_uses_only_the_local_sign_in_and_obeys_disable_even_for_explicit_requests() {
    let _scratch = Scratch::new();
    assert!(resolve_provider("gemini", None).unwrap().is_none());
    assert!(resolve_provider("gemini", Some("other")).is_err());
    assert!(upsert_provider("gemini", "other", json!({})).is_err());
    assert!(set_current_provider("gemini", "other").is_err());
    set_engine_enabled("gemini", false).unwrap();
    assert!(resolve_provider("gemini", Some(LOCAL_PROVIDER_ID)).is_err());
    set_engine_enabled("gemini", true).unwrap();
    assert!(resolve_provider("gemini", None).unwrap().is_none());
}

#[test]
fn resolve_provider_env_disabled_errors() {
    let _scratch = Scratch::new();
    seed_channel("grok", "chan-a", Some(DISABLED_PROVIDER_ID), json!({}));
    assert!(resolve_provider_env("grok", Some(DISABLED_PROVIDER_ID)).is_err());
    assert!(ensure_engine_enabled("grok").is_err());
    assert!(channel_env("grok").is_empty());
}

#[test]
fn resolve_provider_env_matches_plugin_prefix_and_falls_back() {
    let _scratch = Scratch::new();
    seed_channel(
        "claude",
        "plugin_model-switcher_custom_1789366959743",
        Some("plugin_model-switcher_custom_1789366959743"),
        json!({ "baseUrl": "https://tobapi.example.com", "apiKey": "sk-test" }),
    );
    let env = resolve_provider_env("claude", Some("custom_1789366959743")).unwrap();
    assert_eq!(
        env.get("ANTHROPIC_BASE_URL").map(String::as_str),
        Some("https://tobapi.example.com")
    );
    assert_eq!(
        env.get("ANTHROPIC_AUTH_TOKEN").map(String::as_str),
        Some("sk-test")
    );
    let stale = resolve_provider_env("claude", Some("deleted_channel_123"));
    assert!(stale.unwrap_err().contains("deleted_channel_123"));
}

#[test]
fn find_provider_fails_on_ambiguous_suffix_match() {
    let mut section = ProviderSection::default();
    section.insert(
        "plugin_a_custom_1".into(),
        json!({"baseUrl": "https://a.example"}),
    );
    section.insert(
        "plugin_b_custom_1".into(),
        json!({"baseUrl": "https://b.example"}),
    );
    assert!(find_provider(&section, "custom_1").is_err());
    section.insert(
        "custom_1".into(),
        json!({"baseUrl": "https://exact.example"}),
    );
    let (key, _) = find_provider(&section, "custom_1").unwrap().unwrap();
    assert_eq!(key, "custom_1");
}

#[test]
fn switching_never_writes_native_files_and_order_is_kept() {
    let _scratch = Scratch::new();
    for engine in ENGINES {
        seed_channel(
            engine,
            "chan-a",
            None,
            json!({"baseUrl":"https://a.example", "apiKey":"sk-a"}),
        );
        let paths = super::super::provider_files::provider_file_paths(engine);
        for path in &paths {
            std::fs::create_dir_all(std::path::Path::new(path).parent().unwrap()).unwrap();
            std::fs::write(path, "# the person's own config\n").unwrap();
        }
        for id in ["chan-a", LOCAL_PROVIDER_ID, "chan-a"] {
            set_current_provider(engine, id).unwrap();
            assert_eq!(
                read_config()
                    .unwrap()
                    .section(engine)
                    .unwrap()
                    .current
                    .as_deref(),
                Some(id)
            );
        }
        assert!(set_current_provider(engine, "missing").is_err());
        set_engine_enabled(engine, false).unwrap();
        assert!(ensure_engine_enabled(engine).is_err());
        set_engine_enabled(engine, true).unwrap();
        assert_eq!(
            read_config()
                .unwrap()
                .section(engine)
                .unwrap()
                .current
                .as_deref(),
            Some("chan-a")
        );
        delete_provider(engine, "chan-a").unwrap();
        for path in &paths {
            assert_eq!(
                std::fs::read_to_string(path).unwrap(),
                "# the person's own config\n",
                "{engine}: {path}"
            );
        }
    }
    for id in ["z", "a", "m"] {
        seed_channel("codex", id, None, json!({}));
    }
    assert_eq!(
        read_config()
            .unwrap()
            .section("codex")
            .unwrap()
            .ordered_ids(),
        ["z", "a", "m"]
    );
    reorder_providers("codex", vec!["m".into(), "z".into()]).unwrap();
    assert_eq!(
        read_config()
            .unwrap()
            .section("codex")
            .unwrap()
            .ordered_ids(),
        ["m", "z", "a"]
    );
}

#[test]
fn claude_launch_stages_a_private_overlay() {
    let _scratch = Scratch::new();
    seed_channel(
        "claude",
        "relay",
        Some("relay"),
        json!({
            "baseUrl": "https://relay.example",
            "apiKey": "sk-relay",
            "env": { "ANTHROPIC_DEFAULT_SONNET_MODEL": "relay-sonnet" },
            "settingsConfig": { "hooks": { "x": 1 }, "alwaysThinkingEnabled": true },
        }),
    );
    let launch = channel_launch("claude", Some("sonnet"), None).unwrap();
    assert_eq!(launch.model.as_deref(), Some("relay-sonnet"));
    assert_eq!(launch.args[0], "--settings");
    let staged: Value =
        serde_json::from_str(&std::fs::read_to_string(&launch.args[1]).unwrap()).unwrap();
    assert_eq!(staged["env"]["ANTHROPIC_BASE_URL"], "https://relay.example");
    assert_eq!(staged["env"]["CLAUDE_CODE_OAUTH_TOKEN"], "");
    assert_eq!(staged["apiKeyHelper"], "");
    assert_eq!(staged["alwaysThinkingEnabled"], true);
    assert!(staged.get("hooks").is_none());
    assert_eq!(launch.cleanup_files.len(), 1);
}

#[test]
fn claude_models_resolve_through_channel_aliases() {
    let provider = json!({"model": "sonnet", "settingsConfig": {"model": "haiku"}});
    let env = HashMap::from([
        ("ANTHROPIC_MODEL".into(), "sonnet".into()),
        (
            "ANTHROPIC_DEFAULT_SONNET_MODEL".into(),
            "relay-model".into(),
        ),
    ]);
    for (selected, expected) in [
        (None, "relay-model"),
        (Some("default"), "relay-model"),
        (Some("sonnet"), "relay-model"),
        (Some("sonnet[1m]"), "relay-model[1m]"),
        (Some("custom-id"), "custom-id"),
        (Some("opus"), "opus"),
    ] {
        assert_eq!(
            claude_resolve_model(selected, &provider, &env).as_deref(),
            Some(expected)
        );
    }
    assert_eq!(
        claude_resolve_model(None, &json!({}), &HashMap::new()),
        None
    );
}

#[test]
fn codex_flat_channel_selects_its_own_provider_with_the_key_in_env() {
    let _scratch = Scratch::new();
    seed_channel(
        "codex",
        "flat",
        Some("flat"),
        json!({ "baseUrl": "https://relay.example/v1", "apiKey": "sk-codex", "model": "gpt-x" }),
    );
    let launch = channel_launch("codex", None, None).unwrap();
    assert_eq!(
        launch.env.get("MISTY_CODEX_API_KEY").map(String::as_str),
        Some("sk-codex")
    );
    let joined = launch.args.join(" ");
    assert!(joined.contains("model_provider=\"misty\""), "{joined}");
    assert!(joined.contains("model=\"gpt-x\""), "{joined}");
    assert!(joined.contains("https://relay.example/v1"), "{joined}");
    assert!(
        !joined.contains("sk-codex"),
        "keys never ride the arguments"
    );
    let launch = channel_launch("codex", Some("chosen"), Some("high")).unwrap();
    assert!(!launch.args.iter().any(|arg| arg.starts_with("model=")));
}

#[test]
fn codex_document_tokens_and_headers_move_to_env() {
    let _scratch = Scratch::new();
    let config = "model_provider = \"relay\"\nmodel = \"channel-model\"\nmodel_reasoning_effort = \"low\"\n[model_providers.relay]\nname = \"Relay\"\nbase_url = \"https://relay.example/v1\"\nexperimental_bearer_token = \"tok-1\"\n[model_providers.relay.http_headers]\nX-Route = \"secret-route\"\n";
    seed_channel(
        "codex",
        "doc",
        Some("doc"),
        json!({ "settingsConfig": { "config": config } }),
    );
    assert!(!serde_json::to_string(&read_config().unwrap())
        .unwrap()
        .contains("tok-1"));
    let launch = channel_launch("codex", None, None).unwrap();
    let joined = launch.args.join(" ");
    assert!(
        !joined.contains("tok-1") && !joined.contains("secret-route"),
        "{joined}"
    );
    assert_eq!(
        launch.env.get("MISTY_CODEX_BEARER_0").map(String::as_str),
        Some("tok-1")
    );
    assert_eq!(
        launch.env.get("MISTY_CODEX_HEADER_0_0").map(String::as_str),
        Some("secret-route")
    );
    assert!(joined.contains("model_reasoning_effort=\"low\""));
}

#[test]
fn secrets_split_and_merge_round_trip() {
    let original = json!({
        "name": "x",
        "apiKey": "k1",
        "env": { "FOO_API_KEY": "k2", "PLAIN": "p" },
        "settingsConfig": { "auth": { "OPENAI_API_KEY": "k3" }, "env": { "a/b~TOKEN": "k4" } },
    });
    let mut stripped = original.clone();
    let secrets = split_secrets(&mut stripped);
    assert_eq!(secrets.len(), 4);
    assert!(!stripped.to_string().contains("k1"));
    assert_eq!(stripped["env"]["PLAIN"], "p");
    merge_secrets(&mut stripped, &secrets);
    assert_eq!(stripped, original);
}
