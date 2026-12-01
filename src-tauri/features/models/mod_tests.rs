use super::*;

fn file(url: &str, sha256: &str, mirror: Option<&str>) -> File {
    File {
        url: url.into(),
        sha256: sha256.into(),
        size: 1,
        mirror: mirror.map(str::to_string),
    }
}

fn entry(recipe: &str, shas: &[&str]) -> Entry {
    serde_json::from_value(serde_json::json!({
        "id": "test-model",
        "name": "Test model",
        "maker": "Misty",
        "source": "https://example.com",
        "license": "MIT",
        "description": "A model for tests.",
        "recipe": serde_json::from_str::<Value>(recipe).unwrap(),
        "package": shas
            .iter()
            .map(|sha| serde_json::json!({"url": format!("https://example.com/{sha}.onnx"), "sha256": sha, "size": 1}))
            .collect::<Vec<_>>(),
        "files": {"model": "model.onnx"},
        "disk_mb": 1,
        "memory_mb": 1
    }))
    .unwrap()
}

#[test]
fn each_group_takes_only_recipes_of_its_own_kind() {
    let text: models_runtime::Recipe = serde_json::from_str(r#"{"text": {}}"#).unwrap();
    let caption: models_runtime::Recipe =
        serde_json::from_str(r#"{"caption": {"start_token": 0, "end_token": 1}}"#).unwrap();
    let fitting: Vec<&str> = Group::ALL
        .iter()
        .filter(|(group, _)| group.fits(&text))
        .map(|(_, name)| *name)
        .collect();
    assert_eq!(fitting, ["text"]);
    assert!(Group::Captions.fits(&caption));
    assert!(!Group::Picture.fits(&caption));
    let scopes: std::collections::HashSet<&str> =
        Group::ALL.iter().map(|(group, _)| group.scope()).collect();
    assert_eq!(scopes.len(), 4);
}

#[test]
fn a_file_is_named_by_its_address_and_fetched_from_its_own_mirror_only() {
    let sha = "ab12";
    let own = format!("https://registry.mistysys.com/blobs/{sha}");
    assert_eq!(
        file("https://hf.co/m/model.onnx", sha, Some(&own)).download_url(),
        own
    );
    assert_eq!(
        file(
            "https://hf.co/m/model.onnx",
            sha,
            Some("https://evil.example/x")
        )
        .download_url(),
        "https://hf.co/m/model.onnx"
    );
    assert_eq!(
        file("https://hf.co/m/model.onnx", sha, None).name(),
        Some("model.onnx")
    );
    for url in [
        "https://hf.co/m/",
        "https://hf.co/..",
        "https://hf.co/a\\b.onnx",
    ] {
        assert_eq!(file(url, sha, None).name(), None, "{url}");
    }
}

#[test]
fn a_models_folder_is_named_by_its_files_checksums_in_order() {
    let one = entry(r#"{"text": {}}"#, &["AA", "bb"]);
    let same = entry(r#"{"text": {}}"#, &["aa", "BB"]);
    let swapped = entry(r#"{"text": {}}"#, &["bb", "aa"]);
    assert_eq!(one.key(), same.key());
    assert_ne!(one.key(), swapped.key());
    assert_eq!(one.key().len(), 16);
    assert!(one
        .dir()
        .unwrap()
        .ends_with(format!("models/{}", one.key())));
}

#[test]
fn a_model_is_installed_only_once_its_folder_is_marked_complete() {
    let model = entry(r#"{"text": {}}"#, &["c0ffee-models-mod-test"]);
    let dir = model.dir().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!model.installed());
    std::fs::create_dir_all(&dir).unwrap();
    assert!(!model.installed());
    std::fs::write(dir.join(COMPLETE), model.key()).unwrap();
    assert!(model.installed());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_model_in_use_is_kept_per_group_and_cleared() {
    let scratch = tempfile::tempdir().unwrap();
    let store = database::store::Store::at(scratch.path().join("misty.db"));
    assert_eq!(read_choice(&store, Group::Text), None);
    write_choice(&store, Group::Text, Some("e5-small")).unwrap();
    write_choice(&store, Group::Picture, Some("siglip")).unwrap();
    assert_eq!(
        read_choice(&store, Group::Text).as_deref(),
        Some("e5-small")
    );
    assert_eq!(
        read_choice(&store, Group::Picture).as_deref(),
        Some("siglip")
    );
    write_choice(&store, Group::Text, Some("bge-m3")).unwrap();
    assert_eq!(read_choice(&store, Group::Text).as_deref(), Some("bge-m3"));
    write_choice(&store, Group::Text, None).unwrap();
    assert_eq!(read_choice(&store, Group::Text), None);
    assert_eq!(read_choice(&store, Group::Voice), None);
}

#[test]
fn a_registry_without_models_offers_none() {
    if crate::registry::current().models().is_null() {
        assert!(catalog().is_empty());
        assert!(super::entry("anything").is_none());
    }
}
