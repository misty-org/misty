use super::*;

#[test]
fn validates_version_strings_strictly() {
    assert_eq!(validate_version("latest").unwrap(), "latest");
    assert_eq!(validate_version("1.2.3").unwrap(), "1.2.3");
    assert_eq!(
        validate_version("2.0.0-beta.1+build_4").unwrap(),
        "2.0.0-beta.1+build_4"
    );
    for bad in [
        "",
        "../evil",
        "1.0;rm -rf /",
        "--flag",
        ".hidden",
        "1.0/2.0",
        "1.0 2.0",
        "1.0\n2.0",
    ] {
        assert!(validate_version(bad).is_err(), "should reject {bad:?}");
    }
}

#[test]
fn validates_env_names_and_rejects_blocked_keys() {
    assert_eq!(validate_env_name("MY_FLAG").unwrap(), "MY_FLAG");
    assert_eq!(validate_env_name("ANTHROPIC_LOG").unwrap(), "ANTHROPIC_LOG");
    for bad in [
        "",
        "1BAD",
        "BAD-NAME",
        "LD_PRELOAD",
        "DYLD_INSERT_LIBRARIES",
        "NODE_OPTIONS",
        "PATH",
        "HTTPS_PROXY",
        "GIT_SSH_COMMAND",
    ] {
        assert!(validate_env_name(bad).is_err(), "should reject {bad:?}");
    }
}

#[test]
fn classifies_secret_env_names() {
    assert!(is_secret_env_name("OPENROUTER_API_KEY"));
    assert!(is_secret_env_name("HF_TOKEN"));
    assert!(is_secret_env_name("CUSTOM_SECRET"));
    assert!(!is_secret_env_name("CLAUDE_CODE_MAX_OUTPUT_TOKENS"));
    assert!(!is_secret_env_name("HTTP_TIMEOUT_MS"));
}

#[test]
fn validates_extra_args_and_timeouts() {
    assert_eq!(
        validate_extra_args(&["--verbose".into(), "  ".into(), "--max-turns=5".into()]).unwrap(),
        vec!["--verbose", "--max-turns=5"]
    );
    assert!(validate_extra_args(&["bad\narg".into()]).is_err());
    assert_eq!(validate_timeout_secs(60).unwrap(), 60);
    assert_eq!(validate_timeout_secs(180).unwrap(), 180);
    assert!(validate_timeout_secs(5).is_err());
    assert!(validate_timeout_secs(300).is_err());
}

#[test]
fn patch_deserializes_explicit_null_timeout_as_some_none() {
    let omitted: ProviderLaunchConfigPatch = serde_json::from_str("{}").unwrap();
    assert_eq!(omitted.model_list_timeout_secs, None);

    let cleared: ProviderLaunchConfigPatch =
        serde_json::from_str(r#"{"modelListTimeoutSecs": null}"#).unwrap();
    assert_eq!(cleared.model_list_timeout_secs, Some(None));

    let set: ProviderLaunchConfigPatch =
        serde_json::from_str(r#"{"modelListTimeoutSecs": 120}"#).unwrap();
    assert_eq!(set.model_list_timeout_secs, Some(Some(120)));
}
