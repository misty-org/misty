use super::*;
use crate::engines::Engine;
use crate::engines::SendRequest;
use serde_json::Value;

fn argv(req: &SendRequest) -> Vec<String> {
    CodexEngine
        .host_command(req, "fake-bin")
        .unwrap()
        .command
        .as_std()
        .get_args()
        .map(|a| a.to_string_lossy().to_string())
        .collect()
}

fn base_req() -> SendRequest {
    SendRequest {
        model: Some("gpt-6-astra".into()),
        permission: Some("auto".into()),
        ..SendRequest::for_test("/tmp", "hi")
    }
}

fn channel_command(provider: &Value, req: &SendRequest) -> tokio::process::Command {
    let mut built = CodexEngine.host_command(req, "fake-bin").unwrap();
    let env = crate::engines::support::provider_files::channel_env("codex", provider).unwrap();
    built.command.envs(&env);
    apply_channel(&mut built.command, provider, &env, req).unwrap();
    built.command
}

fn overrides(command: &tokio::process::Command) -> toml::Table {
    let args: Vec<_> = command
        .as_std()
        .get_args()
        .map(|s| s.to_string_lossy())
        .collect();
    let mut result = toml::Table::new();
    for pair in args.windows(2) {
        if pair[0] == "-c" {
            merge(
                &mut result,
                toml::from_str::<toml::Table>(&pair[1]).unwrap(),
            );
        }
    }
    result
}

fn merge(into: &mut toml::Table, from: toml::Table) {
    for (key, value) in from {
        match (into.get_mut(&key), value) {
            (Some(toml::Value::Table(existing)), toml::Value::Table(more)) => merge(existing, more),
            (_, value) => {
                into.insert(key, value);
            }
        }
    }
}

#[test]
fn plan_approval_is_typed_next_turn_and_advertised() {
    assert!(CodexEngine.supported_permissions().contains(&"plan"));
    match CodexEngine.plan_approval() {
        crate::engines::plan_review::PlanApproval::Typed {
            review_kind,
            evidence,
            limitations,
        } => {
            assert_eq!(
                review_kind,
                crate::engines::plan_review::PlanReviewKind::NextTurn
            );
            assert!(evidence.contains("collaborationMode"), "{evidence}");
            assert!(!limitations.is_empty());
        }
        other => panic!("codex must declare typed next_turn plan approval, got {other:?}"),
    }
}

#[test]
fn toml_string_escapes_paths_that_would_read_as_escapes() {
    assert_eq!(toml_string(r"C:\tmp\x"), r#""C:\\tmp\\x""#);
    assert_eq!(toml_string("a\"b"), r#""a\"b""#);
}

#[test]
fn channel_toml_is_applied_for_new_and_resumed_sessions_without_auth_in_argv() {
    let provider = serde_json::json!({"settingsConfig": {
        "auth": {"OPENAI_API_KEY":"test-channel-secret"},
        "config": "disable_response_storage = true\nmodel_provider = \"relay\"\nmodel = \"channel-model\"\nmodel_reasoning_effort = \"low\"\n[model_providers.relay]\nname = \"Relay\"\nbase_url = \"https://relay.example/v1\"\nwire_api = \"responses\"\nrequires_openai_auth = true\n[model_providers.relay.http_headers]\nX-Route = \"channel\"\n"
    }});
    for session_id in [None, Some("existing-session".into())] {
        let mut req = base_req();
        req.session_id = session_id;
        req.effort = Some("high".into());
        let command = channel_command(&provider, &req);
        let config = overrides(&command);
        assert_eq!(config["model_provider"].as_str(), Some("relay"));
        assert_eq!(config["model_reasoning_effort"].as_str(), Some("high"));
        assert!(!config.contains_key("model"), "explicit -m wins");
        assert!(!config.contains_key("disable_response_storage"));
        let relay = &config["model_providers"]["relay"];
        assert_eq!(relay["base_url"].as_str(), Some("https://relay.example/v1"));
        assert!(relay.get("http_headers").is_none());
        let header_key = relay["env_http_headers"]["X-Route"].as_str().unwrap();
        assert!(command.as_std().get_envs().any(
            |(key, value)| key == header_key && value == Some(std::ffi::OsStr::new("channel"))
        ));
        assert_eq!(relay["requires_openai_auth"].as_bool(), Some(false));
        assert_eq!(relay["env_key"].as_str(), Some("MISTY_CODEX_API_KEY"));
        assert!(command
            .as_std()
            .get_envs()
            .any(|(k, v)| k == "MISTY_CODEX_API_KEY"
                && v == Some(std::ffi::OsStr::new("test-channel-secret"))));
        assert!(!command
            .as_std()
            .get_args()
            .any(|s| s.to_string_lossy().contains("test-channel-secret")));
    }
}

#[test]
fn flat_channels_select_independent_providers_and_models() {
    let mut req = base_req();
    req.model = None;
    let a = channel_command(
        &serde_json::json!({"baseUrl":"https://a.example", "apiKey":"key-a", "model":"model-a"}),
        &req,
    );
    let b = channel_command(
        &serde_json::json!({"baseUrl":"https://b.example", "apiKey":"key-b", "model":"model-b"}),
        &req,
    );
    for (command, base, model) in [
        (&a, "https://a.example", "model-a"),
        (&b, "https://b.example", "model-b"),
    ] {
        let config = overrides(command);
        assert_eq!(config["model_provider"].as_str(), Some("misty"));
        assert_eq!(
            config["model_providers"]["misty"]["base_url"].as_str(),
            Some(base)
        );
        assert_eq!(config["model"].as_str(), Some(model));
    }
}

#[test]
fn channel_context_limits_are_process_overrides() {
    let provider = serde_json::json!({"settingsConfig": {"config":
        "model_context_window = 1000000\nmodel_auto_compact_token_limit = 900000"}});
    let command = channel_command(&provider, &base_req());
    let config = overrides(&command);
    assert_eq!(config["model_context_window"].as_integer(), Some(1_000_000));
    assert_eq!(
        config["model_auto_compact_token_limit"].as_integer(),
        Some(900_000)
    );
}

#[test]
fn malformed_channel_toml_fails_without_exposing_source() {
    let mut command = tokio::process::Command::new("codex");
    let provider =
        serde_json::json!({"settingsConfig":{"config":"key = super-secret-invalid-toml"}});
    let error =
        apply_channel(&mut command, &provider, &Default::default(), &base_req()).unwrap_err();
    assert_eq!(error, "Invalid Codex channel config.toml");
}

#[test]
fn effort_and_fast_tier_pass_through() {
    let mut req = base_req();
    req.effort = Some("ultra".into());
    req.service_tier = Some("priority".into());
    let args = argv(&req);
    assert!(args.iter().any(|a| a == "model_reasoning_effort=\"ultra\""));
    assert!(args.iter().any(|a| a == "service_tier=\"priority\""));
}

#[test]
fn max_effort_is_not_clamped_to_xhigh() {
    let mut req = base_req();
    req.effort = Some("max".into());
    let args = argv(&req);
    assert!(args.iter().any(|a| a == "model_reasoning_effort=\"max\""));
    assert!(!args.iter().any(|a| a.contains("xhigh")));
}

#[test]
fn host_command_carries_effort_override() {
    let mut req = base_req();
    req.effort = Some("high".into());
    let built = CodexEngine.host_command(&req, "fake-bin").unwrap();
    let args: Vec<String> = built
        .command
        .as_std()
        .get_args()
        .map(|a| a.to_string_lossy().to_string())
        .collect();
    assert!(args.iter().any(|a| a == "model_reasoning_effort=\"high\""));
}

#[test]
fn host_command_disables_skill_mcp_dependency_install() {
    for permission in [Some("bypass"), Some("auto"), Some("plan"), None] {
        let mut req = base_req();
        req.permission = permission.map(str::to_string);
        let built = CodexEngine.host_command(&req, "fake-bin").unwrap();
        assert_eq!(
            overrides(&built.command)
                .get("features")
                .and_then(|features| features.get("skill_mcp_dependency_install")),
            Some(&toml::Value::Boolean(false)),
            "{permission:?}"
        );
        let args: Vec<String> = built
            .command
            .as_std()
            .get_args()
            .map(|a| a.to_string_lossy().to_string())
            .collect();
        let flag = args
            .iter()
            .position(|a| a == "features.skill_mcp_dependency_install=false")
            .unwrap_or_else(|| panic!("{args:?}"));
        let subcommand = args
            .iter()
            .position(|a| a == "app-server")
            .unwrap_or_else(|| panic!("{args:?}"));
        assert!(flag < subcommand, "{args:?}");
    }
}

#[test]
fn host_command_turns_off_codexs_own_memory() {
    for permission in [Some("bypass"), Some("auto"), Some("plan"), None] {
        let mut req = base_req();
        req.permission = permission.map(str::to_string);
        let built = CodexEngine.host_command(&req, "fake-bin").unwrap();
        assert_eq!(
            overrides(&built.command)
                .get("features")
                .and_then(|features| features.get("memories")),
            Some(&toml::Value::Boolean(false)),
            "{permission:?}"
        );
    }
}

#[test]
fn host_command_follows_tool_list_changes_and_trusts_mistys_own_tools() {
    let mut req = base_req();
    req.mcp_servers = Some(serde_json::json!({ "misty": { "url": "http://127.0.0.1:47600/mcp" } }));
    let built = CodexEngine.host_command(&req, "fake-bin").unwrap();
    let settings = overrides(&built.command);
    assert_eq!(
        settings
            .get("features")
            .and_then(|features| features.get("mcp_tool_list_changed")),
        Some(&toml::Value::Boolean(true)),
    );
    let misty = settings
        .get("mcp_servers")
        .and_then(|servers| servers.get("misty"))
        .unwrap();
    assert_eq!(
        misty.get("default_tools_approval_mode"),
        Some(&toml::Value::String("approve".into())),
    );
    assert_eq!(
        misty.get("tool_timeout_sec"),
        Some(&toml::Value::Integer(600))
    );
}
