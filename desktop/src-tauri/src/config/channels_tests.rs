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
        support::clear_secrets();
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
    for engine in ENGINES.into_iter().filter(|engine| *engine != "gemini") {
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
