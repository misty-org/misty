use super::*;

fn fixture_workspace(path: &Path) -> Workspace {
    Workspace {
        root: path.into(),
        misty: path.into(),
        server: path.join("server"),
        cli: path.join("cli"),
        website: path.join("website"),
        features: path.join("desktop/src/features"),
        cloud: path.join("cloud"),
    }
}

#[test]
fn cli_loader_enforces_ownership() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = fixture_workspace(tmp.path());
    let path = workspace.cli.join(".env/common.env");
    write_private(&path, b"MISTY_DEV_SIGNING_IDENTITY=fixture\n").unwrap();
    let values = read_selected_cli_files(&workspace, &["common.env"]).unwrap();
    assert_eq!(values["MISTY_DEV_SIGNING_IDENTITY"], "fixture");
    write_private(&path, b"APPLE_SIGNING_IDENTITY=fixture\n").unwrap();
    assert!(read_selected_cli_files(&workspace, &["common.env"]).is_err());
    write_private(&path, b"MISTY_UNKNOWN_SETTING=fixture\n").unwrap();
    assert!(read_selected_cli_files(&workspace, &["common.env"]).is_err());
    write_private(
        &path,
        b"MISTY_DEV_SIGNING_IDENTITY=one\nMISTY_DEV_SIGNING_IDENTITY=two\n",
    )
    .unwrap();
    assert!(read_selected_cli_files(&workspace, &["common.env"]).is_err());
}

#[test]
fn invalid_private_values_do_not_appear_in_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = fixture_workspace(tmp.path());
    for (path, cli) in [
        (root(&workspace).join("storage.env"), false),
        (workspace.cli.join(".env/common.env"), true),
    ] {
        write_private(&path, b"INVALID KEY=private-fixture-token\n").unwrap();
        let result = if cli {
            read_cli_files(&workspace)
        } else {
            read(&workspace)
        };
        let error = format!("{:#}", result.unwrap_err());
        assert!(!error.contains("private-fixture-token"));
    }
}

#[test]
fn set_replaces_export_assignments_without_creating_duplicates() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = fixture_workspace(tmp.path());
    let path = root(&workspace).join("observability.env");
    write_private(&path, b"export MISTY_METRICS_TOKEN=old\n").unwrap();
    set(&workspace, "MISTY_METRICS_TOKEN", "new-$literal").unwrap();
    assert_eq!(
        read(&workspace).unwrap()["MISTY_METRICS_TOKEN"],
        "new-$literal"
    );
}

#[test]
fn development_generation_preserves_keys() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = fixture_workspace(tmp.path());
    init(&workspace).unwrap();
    assert!(crate::server::validate_development_secrets(&workspace).is_err());
    crate::server::initialize_development_secrets(&workspace).unwrap();
    let path = root(&workspace).join("livekit.env");
    let original = fs::read(&path).unwrap();
    crate::server::initialize_development_secrets(&workspace).unwrap();
    assert_eq!(fs::read(path).unwrap(), original);
    crate::server::validate_development_secrets(&workspace).unwrap();
}

#[test]
fn settings_of_the_retired_collaboration_worker_are_ignored() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = fixture_workspace(tmp.path());
    let base = root(&workspace);
    write_private(
        &base.join("crypto/journal.env"),
        b"JOURNAL_COLLAB_ROOM_SALT=private-fixture-salt\nJOURNAL_COLLAB_TICKET_PRIVATE_KEY=private-fixture-key\n",
    )
    .unwrap();
    write_private(
        &base.join("cloudflare.env"),
        b"PARTYKIT_HOST=fixture.workers.dev\nMISTY_CLOUDFLARE_WORKER_NAME=fixture\nMISTY_CLOUDFLARE_WORKER_HOST=fixture.workers.dev\nCLOUDFLARE_TUNNEL_TOKEN=tunnel\n",
    )
    .unwrap();
    let values = read(&workspace).unwrap();
    assert_eq!(values["CLOUDFLARE_TUNNEL_TOKEN"], "tunnel");
    assert!(values
        .keys()
        .all(|name| !name.starts_with("JOURNAL_COLLAB_") && !name.contains("WORKER")));
    assert!(!values.contains_key("PARTYKIT_HOST"));
    assert!(set(&workspace, "PARTYKIT_HOST", "fixture.workers.dev").is_err());
}

#[test]
fn every_name_has_one_owner() {
    let owners = ownership().unwrap();
    assert!(owners.len() > 20);
    assert_eq!(owners["LIVEKIT_API_SECRET"], "livekit.env");
    assert_eq!(owners["MISTY_OPERATOR_TOKEN"], "misty.env");
    assert!(!owners.contains_key("JOURNAL_COLLAB_ROOM_SALT"));
    assert_eq!(owners["MISTY_AUTH_SIGNING_KEY"], "misty.env");
    assert_eq!(owners["MISTY_AUTH_SIGNING_KEY_PREVIOUS"], "misty.env");
}

#[test]
fn a_misplaced_key_is_refused_without_showing_it() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = fixture_workspace(tmp.path());
    let base = root(&workspace);
    write_private(
        &base.join("spaces.env"),
        b"SPACE_LINK_ENCRYPTION_KEY=private-fixture-key\n",
    )
    .unwrap();
    assert_eq!(
        read(&workspace).unwrap()["SPACE_LINK_ENCRYPTION_KEY"],
        "private-fixture-key"
    );
    write_private(
        &base.join("oauth.env"),
        b"SPACE_LINK_ENCRYPTION_KEY=private-misplaced-key\n",
    )
    .unwrap();
    let error = read(&workspace).unwrap_err().to_string();
    assert!(error.contains("belongs in"));
    assert!(!error.contains("private-misplaced-key"));
}

#[test]
fn left_over_files_and_moved_or_removed_names_are_reported_where_they_are() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = fixture_workspace(tmp.path());
    let base = root(&workspace);
    configure_for_tests(&workspace);
    assert!(problems(&workspace).unwrap().is_empty());
    write_private(
        &base.join("observability.env"),
        b"MISTY_OWNER_EMAIL=owner@example.com\nMISTY_ALLOWED_ORIGINS=x\nMISTY_HOST_PORT=8081\nMISTY_METRICS_TOKEN=metrics\n",
    )
    .unwrap();
    write_private(
        &base.join("runtime.env"),
        b"MISTY_OPERATOR_TOKEN=private-operator\n",
    )
    .unwrap();
    write_private(
        &base.join("crypto/documents.env"),
        b"DOCUMENT_SIGNING_KEY=private-fixture-key\n",
    )
    .unwrap();
    let values = read(&workspace).unwrap();
    assert!(!values.contains_key("MISTY_URL"));
    assert!(!values.contains_key("MISTY_OWNER_EMAIL"));
    assert!(!values.contains_key("MISTY_ALLOWED_ORIGINS"));
    assert!(!values.contains_key("MISTY_HOST_PORT"));
    assert_eq!(values["MISTY_METRICS_TOKEN"], "metrics");
    let found = problems(&workspace).unwrap().join("\n");
    for expected in [
        "runtime.env is left over",
        "documents.env is left over",
        "MISTY_HOST_PORT goes in",
        "MISTY_OWNER_EMAIL goes in",
        "MISTY_ALLOWED_ORIGINS is no longer a server setting",
    ] {
        assert!(found.contains(expected), "{expected}: {found}");
    }
    assert!(!found.contains("private-fixture-key"));
    assert!(!found.contains("private-operator"));
    assert!(set(&workspace, "MISTY_OPEN_SIGNUP", "on")
        .unwrap_err()
        .to_string()
        .contains("misty.conf"));
    assert!(set(&workspace, "PORT", "8080")
        .unwrap_err()
        .to_string()
        .contains("no longer"));
}

#[test]
fn email_secrets_follow_misty_email() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = fixture_workspace(tmp.path());
    configure_for_tests(&workspace);
    set(&workspace, "MAILJET_API_KEY", "private-fixture-key").unwrap();
    let found = problems(&workspace).unwrap().join("\n");
    assert!(found.contains("MAILJET_API_KEY is set while MISTY_EMAIL isn't on"));
    assert!(!found.contains("private-fixture-key"));
    let conf = conf_path(&workspace);
    crate::misty_conf::write_values(&conf, "server", &[("MISTY_EMAIL", "on".into())], true)
        .unwrap();
    let found = problems(&workspace).unwrap().join("\n");
    assert!(found.contains("MAILJET_SECRET_KEY is missing"));
    assert!(found.contains("MISTY_EMAIL_FROM is missing"));
    set(&workspace, "MAILJET_SECRET_KEY", "private-fixture-secret").unwrap();
    set(&workspace, "MISTY_EMAIL_FROM", "hello@example.com").unwrap();
    assert!(problems(&workspace).unwrap().is_empty());
}

#[test]
fn policy_values_are_checked_and_say_where_they_go() {
    let conf = Path::new("/home/me/.misty/misty.conf");
    let good: BTreeMap<String, String> = [
        ("MISTY_URL", "API.example.com"),
        ("MISTY_OWNER_EMAIL", "owner@example.com"),
        ("MISTY_OPEN_SIGNUP", "off"),
        ("MISTY_EMAIL", "off"),
        ("MISTY_SIGNUP_LIMITS", "{\"spaces\":3}"),
        ("MISTY_SPACE_LEVELS", "unlimited"),
        ("MISTY_MIN_APP_VERSION", "0.1.0-beta.2"),
        ("MISTY_HOST_PORT", "8081"),
        ("MISTY_API_IMAGE", "ghcr.io/misty-org/misty-server-api:1"),
        (
            "MISTY_TOOLS_IMAGE",
            "ghcr.io/misty-org/misty-server-tools:1",
        ),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .collect();
    assert!(policy_problems(&good, conf, true).is_empty());
    let mut without_owner = good.clone();
    without_owner.remove("MISTY_OWNER_EMAIL");
    assert!(policy_problems(&without_owner, conf, true).is_empty());
    let missing = policy_problems(&BTreeMap::new(), conf, true);
    assert_eq!(missing.len(), 9);
    assert!(missing[0].contains("/home/me/.misty/misty.conf under [server]"));
    for (name, bad) in [
        ("MISTY_URL", "https://api.example.com"),
        ("MISTY_OWNER_EMAIL", "owner"),
        ("MISTY_OPEN_SIGNUP", "1"),
        ("MISTY_EMAIL", "true"),
        ("MISTY_SIGNUP_LIMITS", "[1]"),
        ("MISTY_SPACE_LEVELS", "none"),
        ("MISTY_MIN_APP_VERSION", "v1"),
        ("MISTY_EMAIL_FROM", "hello@example.com"),
        ("MISTY_CALLS", "1"),
        ("MISTY_HOST_PORT", "0"),
        ("MISTY_PORT", "http"),
        ("MISTY_LIVEKIT_TURN_UDP_PORT", "high"),
        ("MISTY_SECRET_KEY", "x"),
    ] {
        let mut values = good.clone();
        values.insert(name.to_owned(), bad.to_owned());
        let found = policy_problems(&values, conf, true);
        assert_eq!(found.len(), 1, "{name}: {found:?}");
        assert!(found[0].starts_with(name), "{found:?}");
    }
}

#[test]
fn an_unknown_file_is_still_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = fixture_workspace(tmp.path());
    write_private(&root(&workspace).join("stray.env"), b"NOT_A_SETTING=1\n").unwrap();
    assert!(read(&workspace)
        .unwrap_err()
        .to_string()
        .contains("unknown environment file"));
}

#[test]
#[cfg(unix)]
fn keys_require_private_files() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let workspace = fixture_workspace(tmp.path());
    let path = root(&workspace).join("spaces.env");
    write_private(&path, b"SPACE_LINK_ENCRYPTION_KEY=private-fixture-key\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let error = read(&workspace).unwrap_err().to_string();
    assert!(error.contains("must not be accessible"));
    assert!(!error.contains("private-fixture-key"));
}

#[test]
fn optional_files_are_created_only_when_configured() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = Workspace {
        root: tmp.path().to_path_buf(),
        misty: tmp.path().to_path_buf(),
        server: tmp.path().join("server"),
        cli: tmp.path().join("cli"),
        website: tmp.path().join("website"),
        features: tmp.path().join("desktop/src/features"),
        cloud: tmp.path().join("cloud"),
    };
    init(&workspace).unwrap();
    assert!(!workspace.cli.join(".env").exists());
    assert!(read_cli_files(&workspace).unwrap().is_empty());
    let integration = root(&workspace).join("oauth.env");
    assert!(!integration.exists());
    let before = read(&workspace).unwrap();
    assert!(!before.contains_key("GOOGLE_CLIENT_SECRET"));
    set(&workspace, "GOOGLE_CLIENT_SECRET", "fixture").unwrap();
    assert_eq!(read(&workspace).unwrap()["GOOGLE_CLIENT_SECRET"], "fixture");
    fs::remove_file(integration).unwrap();
    init(&workspace).unwrap();
    assert_eq!(read(&workspace).unwrap(), before);
    let error = validate(&workspace).unwrap_err().to_string();
    assert!(error.contains("need attention"));
    assert!(error.contains("CLOUDFLARE_API_TOKEN is missing"));
    assert!(!error.contains("MISTY_OWNER_EMAIL is missing"));
    assert!(!error.contains("GOOGLE_CLIENT_"));
    assert!(error.contains("R2_SECRET_KEY is missing"));
}

#[test]
fn owner_email_and_google_oauth_are_optional_with_paired_google_validation() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = fixture_workspace(tmp.path());
    configure_for_tests(&workspace);
    fs::remove_file(root(&workspace).join("oauth.env")).unwrap();
    let conf = conf_path(&workspace);
    let kept: Vec<String> = fs::read_to_string(&conf)
        .unwrap()
        .lines()
        .filter(|line| !line.trim_start().starts_with("MISTY_OWNER_EMAIL"))
        .map(str::to_owned)
        .collect();
    fs::write(&conf, format!("{}\n", kept.join("\n"))).unwrap();
    assert!(problems(&workspace).unwrap().is_empty());

    set(
        &workspace,
        "GOOGLE_CLIENT_ID",
        "id.apps.googleusercontent.com",
    )
    .unwrap();
    let only_id = problems(&workspace).unwrap().join("\n");
    assert!(
        only_id.contains("GOOGLE_CLIENT_SECRET is missing"),
        "{only_id}"
    );

    fs::remove_file(root(&workspace).join("oauth.env")).unwrap();
    set(&workspace, "GOOGLE_CLIENT_SECRET", "fixture-secret").unwrap();
    let only_secret = problems(&workspace).unwrap().join("\n");
    assert!(
        only_secret.contains("GOOGLE_CLIENT_ID is missing"),
        "{only_secret}"
    );

    set(
        &workspace,
        "GOOGLE_CLIENT_ID",
        "id.apps.googleusercontent.com",
    )
    .unwrap();
    assert!(problems(&workspace).unwrap().is_empty());
}

#[test]
fn setup_is_idempotent_and_setting_values_stay_private() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = Workspace {
        root: tmp.path().to_path_buf(),
        misty: tmp.path().to_path_buf(),
        server: tmp.path().join("server"),
        cli: tmp.path().join("cli"),
        website: tmp.path().join("website"),
        features: tmp.path().join("desktop/src/features"),
        cloud: tmp.path().join("cloud"),
    };
    init(&workspace).unwrap();
    crate::server::initialize_development_secrets(&workspace).unwrap();
    crate::server::validate_development_secrets(&workspace).unwrap();
    let first = read(&workspace).unwrap();
    crate::server::initialize_development_secrets(&workspace).unwrap();
    assert_eq!(
        read(&workspace).unwrap(),
        first,
        "repeating setup must keep the same keys"
    );

    set(&workspace, "MISTY_METRICS_TOKEN", "test-$literal-secret").unwrap();
    init(&workspace).unwrap();
    crate::server::initialize_development_secrets(&workspace).unwrap();
    let second = read(&workspace).unwrap();
    assert_eq!(second["MISTY_METRICS_TOKEN"], "test-$literal-secret");
    for (name, value) in first {
        assert_eq!(second[&name], value, "{name} changed on rerun");
    }
    assert!(set(&workspace, "UNKNOWN", "x").is_err());
    assert!(set(&workspace, "MISTY_METRICS_TOKEN", "x\nINJECTED=bad").is_err());
    assert!(validate(&workspace).is_err());
    configure_for_tests(&workspace);
    validate(&workspace).unwrap();
    set_policy(&workspace, "MISTY_URL", "https://api.example.com/v1").unwrap();
    assert!(validate(&workspace).is_err());
}

#[test]
fn an_email_setting_is_one_address() {
    for value in ["Owner@Misty.Example", " owner@misty.example "] {
        assert!(validate::one_address(value), "{value:?}");
    }
    for value in [
        "",
        "owner",
        "@misty.example",
        "owner@",
        "a@b@misty.example",
        "the owner@misty.example",
    ] {
        assert!(!validate::one_address(value), "{value:?}");
    }
}

#[test]
fn published_images_come_from_one_release() {
    let api = "ghcr.io/misty-org/misty-server-api:0a9c9318@sha256:abc";
    let tools = "ghcr.io/misty-org/misty-server-tools:0a9c9318@sha256:def";
    assert!(validate::validate_images(None, None).is_ok());
    assert!(validate::validate_images(Some(""), Some("")).is_ok());
    assert!(validate::validate_images(Some(api), None).is_ok());
    assert!(validate::validate_images(Some(api), Some(tools)).is_ok());
    assert!(validate::validate_images(Some("misty-api:mine"), Some(tools)).is_ok());
    let other = "ghcr.io/misty-org/misty-server-tools:v1.2.3";
    assert!(validate::validate_images(Some(api), Some(other)).is_err());
    assert!(validate::validate_images(Some("https://ghcr.io/misty-server-api:1"), None).is_err());
    assert!(validate::validate_images(None, Some("misty tools")).is_err());
}

#[test]
fn compose_settings_have_their_own_file() {
    let owners = ownership().unwrap();
    for name in server_names().chain(REMOVED.iter().map(|(name, _)| *name)) {
        assert!(!owners.contains_key(name), "{name}");
        assert!(
            !crate::misty_conf::looks_secret(name) || removed(name).is_some(),
            "{name}"
        );
    }
    for spec in FILES {
        for name in spec.names {
            let provider = PROVIDER_SETTINGS
                .iter()
                .any(|(provider, _, _)| provider == name)
                || EMAIL_NAMES.contains(name)
                || APNS_NAMES.contains(name);
            assert!(
                provider || crate::misty_conf::looks_secret(name),
                "{name} isn't a secret or a provider setting"
            );
        }
    }
}

#[test]
fn model_settings_are_refused_with_the_reason() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = fixture_workspace(tmp.path());
    let error = set(&workspace, "MISTY_AGENT_MODEL", "fixture")
        .unwrap_err()
        .to_string();
    assert!(error.contains("no model keys"), "{error}");
    write_private(
        &root(&workspace).join("observability.env"),
        b"OPENAI_API_KEY=private-fixture-key\n",
    )
    .unwrap();
    let error = read(&workspace).unwrap_err().to_string();
    assert!(error.contains("no model keys"), "{error}");
    assert!(!error.contains("private-fixture-key"));
    assert!(set(&workspace, "MISTY_R2_UPLOAD_URL_TTL", "10m").is_err());
}

#[test]
fn leftover_client_settings_are_reported_without_their_values() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = fixture_workspace(tmp.path());
    let folder = client_root(&workspace);
    write_private(
        &folder.join("gdrive.env"),
        b"MISTY_GDRIVE_CLIENT_ID=g\nMISTY_GDRIVE_CLIENT_SECRET=private-secret\n",
    )
    .unwrap();
    write_private(&folder.join("storage.env"), b"MISTY_DROPBOX_CLIENT_ID=d\n").unwrap();
    write_private(&folder.join("agents.env"), b"OPENAI_API_KEY=x\n").unwrap();
    let found = client_problems(&workspace).unwrap().join("\n");
    for expected in [
        "gdrive.env is left over",
        "storage.env is left over",
        "agents.env is left over",
    ] {
        assert!(found.contains(expected), "{expected}: {found}");
    }
    assert!(!found.contains("onedrive.env"));
    assert!(!found.contains("private-secret"));
}

#[test]
fn setup_fills_provider_values_in_their_files_and_policy_in_misty_conf() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = fixture_workspace(tmp.path());
    let base = root(&workspace);
    write_private(
        &base.join("cloudflare.env"),
        b"CLOUDFLARE_API_TOKEN=private-token\nMISTY_DEV_API_ORIGIN=https://api.example.com\nMISTY_DEV_API_TUNNEL_HOSTNAME=api.example.com\n",
    )
    .unwrap();
    write_private(
        &base.join("storage.env"),
        b"R2_ACCESS_KEY=a\nR2_SECRET_KEY=s\n",
    )
    .unwrap();
    write_private(
        &base.join("oauth.env"),
        b"GOOGLE_CLIENT_ID=id\nGOOGLE_CLIENT_SECRET=secret\n",
    )
    .unwrap();
    prepare_policy(&workspace, || Ok(None)).unwrap();
    let policy = policy(&workspace);
    for (name, value) in [
        ("MISTY_URL", "api.example.com"),
        ("MISTY_HOST_PORT", "8081"),
        ("MISTY_OPEN_SIGNUP", "on"),
    ] {
        assert_eq!(policy[name], value, "{name}");
    }
    let values = read(&workspace).unwrap();
    for (name, value) in [
        ("GOOGLE_CLIENT_ID", "id"),
        ("DB_NAME", "misty_server"),
        ("DB_USER", "misty_app"),
        ("DB_PORT", "5435"),
        ("MISTY_LIVEKIT_TURN_UDP_PORT", "3478"),
        ("R2_ACCESS_KEY", "a"),
    ] {
        assert_eq!(values[name], value, "{name}");
    }
    let found = problems(&workspace)
        .unwrap()
        .into_iter()
        .filter(|problem| !problem.contains(" is missing"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!found.contains("goes in"), "{found}");
    assert!(!found.contains("MISTY_DEV_API_TUNNEL_HOSTNAME"), "{found}");
}
