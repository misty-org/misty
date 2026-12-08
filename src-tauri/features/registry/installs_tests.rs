use super::*;

#[test]
fn keys_are_quoted_for_the_shell() {
    assert_eq!(quoted("a'b c"), "'a'\\''b c'");
    assert!(env_name("BRAVE_API_KEY"));
    assert!(!env_name("brave"));
    assert!(!env_name("A=B"));
}

#[cfg(unix)]
#[test]
fn mcp_keys_are_kept_private_and_cleared_when_empty() {
    use std::os::unix::fs::PermissionsExt;
    let server = format!("test-server-{}", std::process::id());
    let written = write_mcp_keys(
        &server,
        &[
            ("API_KEY".into(), "it's secret".into()),
            ("REGION".into(), "eu".into()),
        ],
    )
    .unwrap();
    let file = std::path::PathBuf::from(&written);
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "API_KEY='it'\\''s secret'\nREGION='eu'\n"
    );
    assert_eq!(
        std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );

    assert_eq!(write_mcp_keys(&server, &[]).unwrap(), "");
    assert!(!file.exists());
    assert_eq!(write_mcp_keys(&server, &[]).unwrap(), "");

    for (server, name, value) in [
        ("../evil", "KEY", "v"),
        ("ok", "lower", "v"),
        ("ok", "9KEY", "v"),
        ("ok", "KEY", "a\0b"),
    ] {
        assert_eq!(
            write_mcp_keys(server, &[(name.into(), value.into())]).unwrap_err(),
            "Those keys can't be kept."
        );
    }
}
