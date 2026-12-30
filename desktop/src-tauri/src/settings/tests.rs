use super::*;
use serde_json::json;

fn test_store() -> (tempfile::TempDir, Store) {
    let directory = tempfile::tempdir().expect("temp dir");
    let store = Store::at(directory.path().join("misty.db"));
    (directory, store)
}

#[test]
fn load_settings_fills_in_defaults_and_keeps_everything_already_saved() {
    let (_directory, store) = test_store();
    save_settings_document(
        &store,
        &json!({
            "general": {
                "custom_general_value": "kept"
            },
            "appearance": {
                "custom_theme": { "accent": "#80aaff" }
            },
            "search": { "automatic_file_discovery_enabled": false },
            "plugin_namespace": {
                "enabled": true
            }
        }),
    )
    .expect("write partial settings");

    let snapshot = load_settings(&store).expect("load settings");
    let document = snapshot.document;
    assert_eq!(
        document
            .get("general")
            .and_then(Value::as_object)
            .and_then(|general| general.get("custom_general_value"))
            .and_then(Value::as_str),
        Some("kept"),
    );
    assert_eq!(
        document
            .get("appearance")
            .and_then(Value::as_object)
            .and_then(|appearance| appearance.get("custom_theme"))
            .and_then(Value::as_object)
            .and_then(|custom_theme| custom_theme.get("accent"))
            .and_then(Value::as_str),
        Some("#80aaff"),
    );
    assert_eq!(
        document
            .get("plugin_namespace")
            .and_then(Value::as_object)
            .and_then(|plugin| plugin.get("enabled"))
            .and_then(Value::as_bool),
        Some(true),
    );
    assert!(document.get("search").is_some());

    for (section, key) in [
        ("general", "reopen_last_session"),
        ("appearance", "app_zoom"),
    ] {
        assert!(
            document
                .get(section)
                .and_then(Value::as_object)
                .is_some_and(|entries| entries.contains_key(key)),
            "{section}.{key} should have been backfilled",
        );
    }
}
