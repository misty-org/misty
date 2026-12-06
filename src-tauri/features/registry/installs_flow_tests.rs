use std::io::Write;

use sha2::{Digest, Sha256};

use super::*;
use crate::app::runtime::MistyRuntime;

fn bundle(entries: &[(&str, &str)]) -> RegistryFile {
    let mut archive = tar::Builder::new(flate2::write::GzEncoder::new(
        Vec::new(),
        flate2::Compression::default(),
    ));
    for (path, text) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(text.len() as u64);
        header.set_mode(0o644);
        header.set_entry_type(tar::EntryType::Regular);
        archive
            .append_data(&mut header, path, text.as_bytes())
            .unwrap();
    }
    let mut encoder = archive.into_inner().unwrap();
    encoder.flush().unwrap();
    let bytes = encoder.finish().unwrap();
    let sha256 = hex::encode(Sha256::digest(&bytes));
    let kept = home().unwrap().join("registry-files").join(&sha256);
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    std::fs::write(&kept, &bytes).unwrap();
    RegistryFile {
        url: format!("https://registry.mistysys.com/blobs/{sha256}"),
        sha256,
        size: bytes.len() as u64,
    }
}

fn request(id: &str, path: &str, bundle: RegistryFile) -> PluginRequest {
    PluginRequest {
        id: id.into(),
        description: "Tidies things".into(),
        repo: "misty-org/plugins".into(),
        commit: "abc123".into(),
        path: path.into(),
        bundle,
        native: Vec::new(),
        skill_targets: Vec::new(),
        accept: None,
    }
}

fn listed(root: &Path) -> Vec<String> {
    let text =
        std::fs::read_to_string(root.join(".claude-plugin").join("marketplace.json")).unwrap();
    let catalog: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(catalog["name"], MARKETPLACE);
    catalog["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|plugin| plugin["name"].as_str().unwrap().to_string())
        .collect()
}

fn mock_app() -> (tauri::App<tauri::test::MockRuntime>, tempfile::TempDir) {
    let app = tauri::test::mock_app();
    let directory = tempfile::Builder::new()
        .prefix("misty-installs-store-")
        .tempdir()
        .unwrap();
    app.manage(MistyRuntime::new_with_data_root(Some(
        directory.path().to_path_buf(),
    )));
    (app, directory)
}

#[tokio::test]
async fn a_plugin_from_a_kept_bundle_is_placed_listed_and_removed() {
    let id = format!("tidy-{}", std::process::id());
    let file = bundle(&[
        (
            ".claude-plugin/plugin.json",
            r#"{"name":"tidy-kit","description":"Tidy"}"#,
        ),
        ("commands/tidy.md", "# Tidy"),
    ]);
    let (name, outcome) = place_plugin(&request(&id, "plugins/tidy", file.clone()))
        .await
        .unwrap();
    assert_eq!(name, "tidy-kit");
    assert!(matches!(outcome, PluginOutcome::Installed { ref placed } if placed.is_empty()));
    let root = marketplace_dir().unwrap();
    let mine = root.join("plugins").join(&id);
    assert!(mine.join("commands").join("tidy.md").is_file());
    assert!(!mine.join(".misty-unpacked").exists());
    assert!(listed(&root).contains(&"tidy-kit".to_string()));
    let unpacked = home().unwrap().join("registry-bundles").join(&file.sha256);
    assert!(unpacked.join(".misty-unpacked").is_file());

    unplace_plugin(&id, &name, &[]).await.unwrap();
    assert!(!mine.exists());
    assert!(!listed(&root).contains(&"tidy-kit".to_string()));
}

#[tokio::test]
async fn a_loose_skill_becomes_a_plugin_named_for_its_entry() {
    let id = format!("loose-{}", std::process::id());
    let file = bundle(&[
        ("SKILL.md", "---\nname: summarize\n---\nSummarize things."),
        ("notes.txt", "kept with the skill"),
    ]);
    let (name, _) = place_plugin(&request(&id, "skills/summarize/", file))
        .await
        .unwrap();
    assert_eq!(name, id);
    let mine = marketplace_dir().unwrap().join("plugins").join(&id);
    let skill = mine.join("skills").join("summarize");
    assert!(skill.join("SKILL.md").is_file());
    assert!(skill.join("notes.txt").is_file());
    let manifest = manifest_of(&mine);
    assert_eq!(manifest["name"], Value::String(id.clone()));
    assert_eq!(manifest["description"], "Tidies things");
    unplace_plugin(&id, &name, &[]).await.unwrap();
}

#[tokio::test]
async fn a_plugin_name_that_isnt_plain_falls_back_to_the_id() {
    let id = format!("odd-{}", std::process::id());
    let file = bundle(&[(".claude-plugin/plugin.json", r#"{"name":"../escape"}"#)]);
    let (name, _) = place_plugin(&request(&id, "x", file)).await.unwrap();
    assert_eq!(name, id);
    unplace_plugin(&id, &name, &[]).await.unwrap();
}

#[tokio::test]
async fn an_id_that_isnt_plain_is_refused_before_anything_is_read() {
    let file = RegistryFile {
        url: "https://registry.mistysys.com/blobs/x".into(),
        sha256: "x".into(),
        size: 1,
    };
    for id in ["", "../up", ".hidden", "-flag", "has space"] {
        assert_eq!(
            place_plugin(&request(id, "x", file.clone()))
                .await
                .unwrap_err(),
            "That isn't a plugin Misty can install."
        );
    }
}

#[tokio::test]
async fn a_bundle_that_isnt_kept_or_named_is_refused() {
    let unnamed = RegistryFile {
        url: "https://example.invalid/bundle".into(),
        sha256: "f".repeat(64),
        size: 10,
    };
    let refused = place_plugin(&request("fine", "x", unnamed))
        .await
        .unwrap_err();
    assert_eq!(refused, "The registry names a file Misty won't take.");
}

#[tokio::test]
async fn a_bundles_text_is_its_first_markdown_unless_a_path_is_named() {
    let file = bundle(&[
        ("README.md", "# Read me"),
        ("about.md", "# About"),
        ("docs/guide.md", "# Guide"),
        ("tool.json", "{}"),
    ]);
    assert_eq!(
        registry_bundle_text(file.clone(), None).await.unwrap(),
        "# Read me"
    );
    assert_eq!(
        registry_bundle_text(file.clone(), Some(String::new()))
            .await
            .unwrap(),
        "# Read me"
    );
    assert_eq!(
        registry_bundle_text(file.clone(), Some("docs/guide.md".into()))
            .await
            .unwrap(),
        "# Guide"
    );
    assert!(registry_bundle_text(file, Some("../outside.md".into()))
        .await
        .is_err());
    let plain = bundle(&[("tool.json", "{\"plain\": true}")]);
    assert_eq!(
        registry_bundle_text(plain, None).await.unwrap_err(),
        "The bundle holds no Markdown."
    );
}

#[test]
fn installs_are_recorded_read_back_and_forgotten() {
    let (app, _directory) = mock_app();
    let handle = app.handle();
    assert!(records(handle).unwrap().is_empty());
    let placed = vec![Placed {
        engine: "claude".into(),
        how: "plugin".into(),
        skills: vec!["summarize".into()],
        parts: vec!["skills".into()],
        plugin: Some("tidy-kit".into()),
    }];
    record(handle, "plugins", "tidy", "abc", "tidy-kit", &placed).unwrap();
    record(handle, "plugins", "other", "def", "other", &[]).unwrap();
    record(handle, "plugins", "tidy", "abd", "tidy-kit", &placed).unwrap();
    let mut held = records(handle).unwrap();
    held.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(held.len(), 2);
    let tidy = &held[1];
    assert_eq!(
        (tidy.kind.as_str(), tidy.id.as_str(), tidy.digest.as_str()),
        ("plugins", "tidy", "abd")
    );
    assert_eq!(tidy.name, "tidy-kit");
    assert_eq!(tidy.placed.len(), 1);
    assert_eq!(tidy.placed[0].skills, vec!["summarize".to_string()]);
    assert!(tidy.installed_at > 0);
    forget(handle, "plugins", "tidy").unwrap();
    forget(handle, "skills", "other").unwrap();
    let left: Vec<String> = records(handle)
        .unwrap()
        .into_iter()
        .map(|one| one.id)
        .collect();
    assert_eq!(left, vec!["other".to_string()]);
}

#[test]
fn a_record_with_an_unreadable_body_reads_as_empty() {
    let (app, _directory) = mock_app();
    let handle = app.handle();
    store(handle)
        .connect()
        .unwrap()
        .execute(
            "INSERT INTO registry_installs(kind, id, digest, placed, installed_at) VALUES('skills', 'x', 'd', 'not json', 5)",
            [],
        )
        .unwrap();
    let held = records(handle).unwrap();
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].name, "");
    assert!(held[0].placed.is_empty());
    assert_eq!(held[0].installed_at, 5);
}
