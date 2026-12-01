use super::*;

fn model(id: &str) -> EngineModel {
    EngineModel {
        id: id.into(),
        name: None,
        description: None,
        provider: "p".into(),
        context_window: None,
    }
}

#[cfg(unix)]
fn script(dir: &std::path::Path, body: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("fake-engine");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.to_string_lossy().into_owned()
}

#[cfg(unix)]
#[tokio::test]
async fn a_probe_returns_what_the_engine_printed_with_its_arguments() {
    let dir = tempfile::tempdir().unwrap();
    let bin = script(dir.path(), "echo \"args: $*\"");
    let out = run_probe(&bin, &["debug", "models"], "debug models")
        .await
        .unwrap();
    assert_eq!(out, "args: debug models\n");
}

#[cfg(unix)]
#[tokio::test]
async fn a_failing_or_missing_engine_says_which_probe_failed() {
    let dir = tempfile::tempdir().unwrap();
    let bin = script(dir.path(), "echo oops >&2; exit 3");
    let error = run_probe(&bin, &[], "models").await.unwrap_err();
    assert!(error.starts_with(&format!("{bin} models exited with")));

    let missing = dir.path().join("not-there").to_string_lossy().into_owned();
    let error = run_probe(&missing, &[], "models").await.unwrap_err();
    assert!(error.starts_with(&format!("failed to run {missing}")));
}

#[test]
fn the_config_names_the_active_model() {
    let dir = tempfile::tempdir().unwrap();
    assert!(config_toml_model(dir.path(), "model", "openai").is_none());
    std::fs::write(
        dir.path().join("config.toml"),
        "model = \"gpt-5.2-codex\"\n[profiles.x]\nmodel = \"no\"\n",
    )
    .unwrap();
    let found = config_toml_model(dir.path(), "model", "openai").unwrap();
    assert_eq!(found.id, "gpt-5.2-codex");
    assert_eq!(found.provider, "openai");
    assert!(config_toml_model(dir.path(), "review_model", "openai").is_none());
}

#[test]
fn alias_tables_list_each_alias_with_its_name_provider_and_window() {
    let root: toml::Value = toml::from_str(
        r#"
        [models.fast]
        display = "Fast one"
        provider = "relay"
        max_context_size = 200000

        [models.big]
        display = "big"
        context = -5

        [models.plain]
        "#,
    )
    .unwrap();
    let fields = AliasFields {
        name_keys: &["display"],
        context_keys: &["max_context_size", "context"],
        provider_key: Some("provider"),
    };
    let listed = alias_table_catalog(&root, "models", "kimi", &fields);
    let ids: Vec<&str> = listed.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["big", "fast", "plain"]);
    assert_eq!(listed[0].name, None);
    assert_eq!(listed[0].context_window, None);
    assert_eq!(listed[1].name.as_deref(), Some("Fast one"));
    assert_eq!(listed[1].provider, "relay");
    assert_eq!(listed[1].context_window, Some(200_000));
    assert_eq!(listed[2].provider, "kimi");
    assert!(alias_table_catalog(&root, "missing", "kimi", &fields).is_empty());
}

#[test]
fn the_default_is_moved_to_the_front_only_when_listed() {
    let mut models = vec![model("a"), model("b"), model("c")];
    promote_default(&mut models, Some("c"));
    assert_eq!(
        models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        ["c", "a", "b"]
    );
    promote_default(&mut models, Some("zz"));
    promote_default(&mut models, None);
    assert_eq!(models[0].id, "c");
    let first = with_default_first(models, Some(model("c")));
    assert_eq!(first[0].id, "c");
}

#[test]
fn an_unknown_catalog_is_not_authoritative() {
    let unknown = EngineCatalog::unknown();
    assert!(!unknown.authoritative);
    assert!(unknown.models.is_empty());
    let bare = EffortLevel::bare("high");
    assert_eq!(bare.id, "high");
    assert!(bare.name.is_none());
}
