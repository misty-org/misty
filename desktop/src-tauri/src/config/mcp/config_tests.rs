use super::*;

struct TempDir(PathBuf);
impl TempDir {
    fn new(tag: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("misty-mcp-test-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn redacts_sensitive_url_parts() {
    assert_eq!(
        redact_url("https://user:pass@example.com/mcp?api_key=abc&x=1"),
        "https://***:***@example.com/mcp?api_key=***&x=1"
    );
    assert_eq!(
        redact_url("https://example.com/mcp?token=abc"),
        "https://example.com/mcp?token=***"
    );
    assert_eq!(
        redact_url("https://example.com/mcp"),
        "https://example.com/mcp"
    );
    assert_eq!(redact_url("not a url?token=abc"), "not a url?***");
}

#[test]
fn sensitive_key_detection() {
    for key in [
        "API_KEY",
        "apiKey",
        "access_token",
        "MY_SECRET",
        "auth-token",
        "password",
        "Authorization",
    ] {
        assert!(is_sensitive_key(key), "{key} should be sensitive");
    }
    for key in ["path", "url", "command", "user", "secretary"] {
        assert!(!is_sensitive_key(key), "{key} should not be sensitive");
    }
}

#[test]
fn codex_toml_roundtrip_preserves_comments_and_unrelated_fields() {
    let dir = TempDir::new("codex-toggle");
    let path = dir.path().join("config.toml");
    std::fs::write(
        &path,
        "# keep me\ntop_level = 1\n\n[mcp_servers.alpha]\ncommand = \"npx\"\nargs = [\"-y\", \"pkg\"]\nenv = { API_KEY = \"secret\", PLAIN = \"x\" }\n\n[other]\nvalue = true\n",
    )
    .unwrap();
    let version = file_hash(&std::fs::read(&path).unwrap());

    let before = read_codex_toml(&path, SOURCE_CODEX_USER).unwrap();
    assert_eq!(before.len(), 1);
    assert!(before[0].enabled);
    assert_eq!(before[0].env_keys, vec!["API_KEY", "PLAIN"]);
    assert_eq!(before[0].args_count, 2);

    set_codex_enabled_in(&path, "alpha", false, &version).unwrap();
    let raw = std::fs::read_to_string(&path).unwrap();
    assert!(raw.contains("# keep me"), "comment preserved: {raw}");
    assert!(raw.contains("top_level = 1"));
    assert!(raw.contains("[other]"));
    let disabled = read_codex_toml(&path, SOURCE_CODEX_USER).unwrap();
    assert!(!disabled[0].enabled);

    let version = file_hash(raw.as_bytes());
    set_codex_enabled_in(&path, "alpha", true, &version).unwrap();
    let enabled = read_codex_toml(&path, SOURCE_CODEX_USER).unwrap();
    assert!(enabled[0].enabled);
}

#[test]
fn codex_version_conflict_blocks_write() {
    let dir = TempDir::new("codex-conflict");
    let path = dir.path().join("config.toml");
    std::fs::write(&path, "[mcp_servers.alpha]\ncommand = \"npx\"\n").unwrap();
    let error = set_codex_enabled_in(&path, "alpha", false, "stale-hash").unwrap_err();
    assert_eq!(error.code, "conflict");
    assert!(std::fs::read_to_string(&path).unwrap().contains("command"));
}

#[test]
fn codex_missing_server_and_table_are_not_found_without_writing() {
    let dir = TempDir::new("codex-missing");
    let path = dir.path().join("config.toml");
    let original = "[mcp_servers.alpha]\ncommand = \"npx\"\n";
    std::fs::write(&path, original).unwrap();
    let version = file_hash(original.as_bytes());
    let error = set_codex_enabled_in(&path, "ghost", false, &version).unwrap_err();
    assert_eq!(error.code, "not_found");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);

    std::fs::write(&path, "top = 1\n").unwrap();
    let version = file_hash(b"top = 1\n");
    let error = set_codex_enabled_in(&path, "alpha", false, &version).unwrap_err();
    assert_eq!(error.code, "not_found");
}

#[test]
fn codex_invalid_toml_is_format_error_without_writing() {
    let dir = TempDir::new("codex-broken");
    let path = dir.path().join("config.toml");
    std::fs::write(&path, "not = [valid").unwrap();
    let error = read_codex_toml(&path, SOURCE_CODEX_USER).unwrap_err();
    assert_eq!(error.code, "format");
    let version = file_hash(b"not = [valid");
    let error = set_codex_enabled_in(&path, "alpha", false, &version).unwrap_err();
    assert_eq!(error.code, "format");
}

fn json_key(value: &str) -> String {
    serde_json::to_string(value).expect("json string")
}

#[test]
fn claude_project_toggle_writes_personal_settings_only() {
    let _guard = crate::config::support::HOME_ENV_LOCK.lock();
    let dir = TempDir::new("claude-project-toggle");
    let mcp = dir.path().join(".mcp.json");
    let settings = dir.path().join(".claude").join("settings.local.json");
    std::fs::write(
        &mcp,
        r#"{"mcpServers":{"alpha":{"command":"npx","env":{"TOKEN":"x"}},"beta":{"url":"https://x/mcp?key=1"}}}"#,
    )
    .unwrap();
    let version = file_hash(&std::fs::read(&mcp).unwrap());

    set_claude_project_enabled(&mcp, &settings, "alpha", false, &version).unwrap();
    let written: Value =
        serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(
        written["disabledMcpjsonServers"],
        serde_json::json!(["alpha"])
    );

    let entries = read_claude_project(dir.path()).unwrap();
    let alpha = entries.iter().find(|entry| entry.name == "alpha").unwrap();
    assert!(!alpha.enabled);
    assert_eq!(alpha.env_keys, vec!["TOKEN"]);
    assert!(alpha.writable);
    let beta = entries.iter().find(|entry| entry.name == "beta").unwrap();
    assert!(beta.enabled);
    assert_eq!(beta.url.as_deref(), Some("https://x/mcp?key=***"));

    let version = file_hash(&std::fs::read(&mcp).unwrap());
    set_claude_project_enabled(&mcp, &settings, "alpha", true, &version).unwrap();
    let written: Value =
        serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert!(written.get("disabledMcpjsonServers").is_none());
    assert_eq!(
        written["enabledMcpjsonServers"],
        serde_json::json!(["alpha"])
    );
}

#[test]
fn claude_project_missing_server_or_conflict_refuses() {
    let dir = TempDir::new("claude-refuse");
    let mcp = dir.path().join(".mcp.json");
    let settings = dir.path().join(".claude").join("settings.local.json");
    std::fs::write(&mcp, r#"{"mcpServers":{"alpha":{"command":"npx"}}}"#).unwrap();
    let version = file_hash(&std::fs::read(&mcp).unwrap());
    let error = set_claude_project_enabled(&mcp, &settings, "ghost", false, &version).unwrap_err();
    assert_eq!(error.code, "not_found");
    assert!(!settings.exists());

    let error = set_claude_project_enabled(&mcp, &settings, "alpha", false, "stale").unwrap_err();
    assert_eq!(error.code, "conflict");
}

#[test]
fn claude_json_scopes_share_the_project_disable_list() {
    let dir = TempDir::new("claude-json");
    let path = dir.path().join(".claude.json");
    let workspace = dir.path().join("ws");
    std::fs::create_dir_all(&workspace).unwrap();
    let workspace_key = workspace.to_string_lossy().into_owned();
    let workspace_json = json_key(&workspace_key);
    std::fs::write(
        &path,
        format!(
            r#"{{"mcpServers":{{"user-server":{{"command":"npx"}}}},"projects":{{{workspace_json}:{{"mcpServers":{{"local-server":{{"url":"https://x/mcp"}}}},"disabledMcpServers":["user-server"]}}}}}}"#
        ),
    )
    .unwrap();
    let entries = read_claude_json(&path, SOURCE_CLAUDE_USER, Some(&workspace_key)).unwrap();
    let user = entries
        .iter()
        .find(|entry| entry.source == SOURCE_CLAUDE_USER)
        .unwrap();
    assert!(!user.enabled);
    assert!(user.writable);
    let local = entries
        .iter()
        .find(|entry| entry.source == SOURCE_CLAUDE_LOCAL)
        .unwrap();
    assert_eq!(local.name, "local-server");
    assert!(local.writable);
    assert!(local.enabled);

    let without = read_claude_json(&path, SOURCE_CLAUDE_USER, None).unwrap();
    assert!(!without[0].writable);
    assert_eq!(
        without[0].readonly_reason_code.as_deref(),
        Some(REASON_NEEDS_WORKSPACE)
    );
}

#[test]
fn claude_user_toggle_writes_the_project_disable_list() {
    let _guard = crate::config::support::HOME_ENV_LOCK.lock();
    let dir = TempDir::new("claude-toggle");
    let path = dir.path().join(".claude.json");
    let workspace = dir.path().join("ws");
    std::fs::create_dir_all(&workspace).unwrap();
    let workspace_key = workspace.to_string_lossy().into_owned();
    let workspace_json = json_key(&workspace_key);
    let original = format!(
        "{{\n  \"mcpServers\": {{\n    \"alpha\": {{ \"command\": \"npx\" }}\n  }},\n  \"projects\": {{\n    {workspace_json}: {{}}\n  }}\n}}\n"
    );
    std::fs::write(&path, &original).unwrap();
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path());

    let entry = write_enabled(
        "claude_user:alpha",
        false,
        &file_hash(original.as_bytes()),
        Some(&workspace_key),
    )
    .unwrap();
    assert!(!entry.enabled);
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        written["projects"][&workspace_key]["disabledMcpServers"],
        serde_json::json!(["alpha"])
    );
    assert!(written["mcpServers"]["alpha"]["command"] == "npx");
    assert!(written["mcpServers"]["alpha"].get("enabled").is_none());

    let entry = write_enabled(
        "claude_user:alpha",
        true,
        &file_hash(&std::fs::read(&path).unwrap()),
        Some(&workspace_key),
    )
    .unwrap();
    assert!(entry.enabled);
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(
        written["projects"][&workspace_key]
            .get("disabledMcpServers")
            .is_none(),
        "empty list is dropped"
    );

    std::env::remove_var("CLAUDE_CONFIG_DIR");
}

#[test]
fn claude_project_keys_match_across_windows_path_spellings() {
    let projects: Map<String, Value> =
        serde_json::from_str(r#"{ "S:/AIWorker/Proj": {}, "/home/u/ws": {} }"#).unwrap();
    assert_eq!(
        workspace_key(&projects, r"\\?\S:\AIWorker\Proj").as_deref(),
        Some("S:/AIWorker/Proj")
    );
    assert_eq!(
        workspace_key(&projects, r"S:\AIWorker\Proj\").as_deref(),
        Some("S:/AIWorker/Proj")
    );
    assert_eq!(
        workspace_key(&projects, "/home/u/ws/").as_deref(),
        Some("/home/u/ws")
    );
    assert!(workspace_key(&projects, r"S:\AIWorker\Other").is_none());
    assert!(project_entry(&projects, r"\\?\S:\AIWorker\Proj").is_some());
    if cfg!(windows) {
        assert_eq!(
            workspace_key(&projects, r"\\?\s:\aiworker\proj").as_deref(),
            Some("S:/AIWorker/Proj")
        );
    }
}

#[test]
fn claude_user_toggle_needs_a_workspace_and_a_known_server() {
    let _guard = crate::config::support::HOME_ENV_LOCK.lock();
    let dir = TempDir::new("claude-toggle-guard");
    let path = dir.path().join(".claude.json");
    let workspace = dir.path().join("ws");
    std::fs::create_dir_all(&workspace).unwrap();
    let workspace_key = workspace.to_string_lossy().into_owned();
    let workspace_json = json_key(&workspace_key);
    std::fs::write(
        &path,
        r#"{"mcpServers":{"alpha":{"command":"npx"}},"projects":{}}"#,
    )
    .unwrap();
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path());

    let error = write_enabled("claude_user:alpha", false, "", None).unwrap_err();
    assert_eq!(error.code, "invalid_input");
    let error = write_enabled("claude_user:alpha", false, "", Some(&workspace_key)).unwrap_err();
    assert_eq!(error.code, "not_found");

    std::fs::write(
        &path,
        format!(
            r#"{{"mcpServers":{{"alpha":{{"command":"npx"}}}},"projects":{{{workspace_json}:{{}}}}}}"#
        ),
    )
    .unwrap();
    let error = write_enabled(
        "claude_user:ghost",
        false,
        &file_hash(&std::fs::read(&path).unwrap()),
        Some(&workspace_key),
    )
    .unwrap_err();
    assert_eq!(error.code, "not_found");
    let error =
        write_enabled("claude_user:alpha", false, "stale", Some(&workspace_key)).unwrap_err();
    assert_eq!(error.code, "conflict");
    assert!(std::fs::read_to_string(&path).unwrap().contains("alpha"));

    std::env::remove_var("CLAUDE_CONFIG_DIR");
}

#[test]
fn write_enabled_rejects_unknown_sources() {
    let error = write_enabled("bogus:alpha", true, "", None).unwrap_err();
    assert_eq!(error.code, "invalid_input");
    let error = write_enabled("codex_project:alpha", true, "", None).unwrap_err();
    assert_eq!(error.code, "invalid_input");
}
