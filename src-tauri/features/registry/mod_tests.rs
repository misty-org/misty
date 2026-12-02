use std::collections::HashMap;

use serde_json::json;

use super::*;

fn sha(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

fn shard_for(path: &str, text: &str) -> Value {
    json!({ "path": path, "sha256": sha(text), "size": text.len() })
}

fn sections(texts: &HashMap<&str, String>) -> Value {
    let mut sections = serde_json::Map::new();
    for (name, text) in texts {
        sections.insert(
            (*name).to_string(),
            shard_for(&format!("index/{name}.json"), text),
        );
    }
    Value::Object(sections)
}

fn bodies() -> HashMap<&'static str, String> {
    SECTIONS
        .iter()
        .map(|name| {
            (
                *name,
                json!({ "data": [{ "id": format!("{name}-1") }] }).to_string(),
            )
        })
        .collect()
}

fn root_with(texts: &HashMap<&str, String>, published_at: &str) -> Value {
    json!({
        "schema": SCHEMA,
        "published_at": published_at,
        "sections": sections(texts),
        "listings": {},
        "extra": "dropped",
    })
}

fn by_path<'a>(
    texts: &'a HashMap<&'static str, String>,
) -> impl Fn(&ShardRef) -> Result<String, String> + 'a {
    move |shard| {
        texts
            .iter()
            .find(|(name, _)| shard.path == format!("index/{name}.json"))
            .map(|(_, text)| text.clone())
            .ok_or_else(|| "missing".to_string())
    }
}

#[test]
fn a_root_assembles_from_the_sections_it_names() {
    let texts = bodies();
    let root = root_with(&texts, "2026-11-30T00:00:00Z");

    let document = assembled(&root, by_path(&texts)).unwrap();

    for name in SECTIONS {
        assert_eq!(document[name][0]["id"], format!("{name}-1"));
    }
    assert_eq!(document["published_at"], "2026-11-30T00:00:00Z");
    assert!(document.get("extra").is_none());
    assert!(document.get("models").is_none());
}

#[test]
fn optional_sections_join_only_when_named() {
    let mut texts = bodies();
    texts.insert("models", json!({ "data": { "text": [] } }).to_string());
    let root = root_with(&texts, "2026-11-30T00:00:00Z");

    let refs = section_refs(&root).unwrap();
    assert!(refs.iter().any(|(name, _)| *name == "models"));
    assert!(!refs.iter().any(|(name, _)| *name == "tools"));
    let document = assembled(&root, by_path(&texts)).unwrap();
    assert_eq!(document["models"], json!({ "text": [] }));
}

#[test]
fn a_root_missing_a_required_section_is_refused() {
    let mut texts = bodies();
    texts.remove("engines");
    let root = root_with(&texts, "2026-11-30T00:00:00Z");

    let error = section_refs(&root).unwrap_err();
    assert!(error.contains("engines"), "{error}");
    assert!(assembled(&root, by_path(&texts)).is_err());
}

#[test]
fn a_section_that_is_not_json_or_has_no_data_is_refused() {
    let mut texts = bodies();
    texts.insert("apps", "not json".into());
    let root = root_with(&texts, "2026-11-30T00:00:00Z");
    assert!(assembled(&root, by_path(&texts))
        .unwrap_err()
        .contains("apps"));

    let mut texts = bodies();
    texts.insert("ignore", json!({ "items": [] }).to_string());
    let root = root_with(&texts, "2026-11-30T00:00:00Z");
    assert!(assembled(&root, by_path(&texts))
        .unwrap_err()
        .contains("ignore"));
}

#[test]
fn a_shard_fits_only_its_exact_bytes() {
    let text = r#"{"data":[]}"#;
    let shard: ShardRef = serde_json::from_value(shard_for("index/apps.json", text)).unwrap();
    assert!(fits(&shard, text));
    assert!(!fits(&shard, r#"{"data":[1]}"#));
    let longer: ShardRef = serde_json::from_value(json!({
        "path": "index/apps.json", "sha256": sha(text), "size": text.len() + 1
    }))
    .unwrap();
    assert!(!fits(&longer, text));
}

#[test]
fn only_a_known_schema_with_a_publish_time_is_used() {
    assert!(usable(
        &json!({ "schema": SCHEMA, "published_at": "2026-01-01" })
    ));
    assert!(!usable(
        &json!({ "schema": SCHEMA + 1, "published_at": "2026-01-01" })
    ));
    assert!(!usable(&json!({ "schema": SCHEMA, "published_at": "" })));
    assert!(!usable(&json!({ "schema": SCHEMA })));
}

#[test]
fn an_older_or_equal_root_never_replaces_the_one_held() {
    let held = current().published_at().to_string();
    assert!(!held.is_empty(), "the bundled copy has a publish time");
    assert!(!newer_than_current(&json!({ "published_at": held })));
    assert!(!newer_than_current(
        &json!({ "published_at": "2000-01-01T00:00:00Z" })
    ));
    assert!(!newer_than_current(&json!({})));
    assert!(newer_than_current(
        &json!({ "published_at": "9999-12-31T00:00:00Z" })
    ));
}

#[test]
fn every_shard_a_document_names_is_kept() {
    let texts = bodies();
    let mut root = root_with(&texts, "2026-11-30T00:00:00Z");
    root["listings"] = json!({
        "skills": {
            "top": { "path": "index/skills/top.json", "sha256": "top-skills", "size": 1 },
            "categories": {
                "writing": { "path": "index/skills/writing.json", "sha256": "writing", "size": 1 },
            },
        },
        "plugins": { "categories": { "dev": { "sha256": "dev" } } },
        "unknown": { "top": { "sha256": "never" } },
    });

    let named = named_shards(&root);

    for text in texts.values() {
        assert!(named.contains(&sha(text)));
    }
    for sha in ["top-skills", "writing", "dev"] {
        assert!(named.iter().any(|one| one == sha), "{sha} is kept");
    }
    assert!(!named.iter().any(|one| one == "never"));
}

#[test]
fn a_listing_is_found_by_kind_and_category() {
    let registry = Registry {
        document: json!({
            "listings": {
                "skills": {
                    "top": { "path": "index/skills/top.json", "sha256": "a", "size": 1 },
                    "categories": {
                        "writing": { "path": "index/skills/writing.json", "sha256": "b", "size": 2 },
                    },
                },
            },
            "apps": [{ "id": "notes" }, { "id": "paint" }],
        }),
    };

    assert_eq!(
        registry.shard_ref("skills", None).unwrap().path,
        "index/skills/top.json"
    );
    assert_eq!(
        registry.shard_ref("skills", Some("writing")).unwrap().size,
        2
    );
    assert!(registry.shard_ref("skills", Some("missing")).is_none());
    assert!(registry.shard_ref("plugins", None).is_none());
    assert_eq!(registry.published_at(), "");
    assert!(registry.app("missing").is_none());
}

#[test]
fn a_signature_misty_cannot_read_is_refused() {
    let root = br#"{"schema":3}"#;
    let keys = [("k", "AAAA")];
    let not_json = verified(root, "nope", &keys).unwrap_err();
    assert!(not_json.contains("readable"));
    let other_alg = json!({ "kid": "k", "alg": "RS256", "signature": "x" }).to_string();
    assert!(verified(root, &other_alg, &keys)
        .unwrap_err()
        .contains("doesn't read"));
    let bad_key = json!({ "kid": "k", "alg": "EdDSA", "signature": "x" }).to_string();
    assert!(verified(root, &bad_key, &keys)
        .unwrap_err()
        .contains("key Misty carries"));
    let real = STANDARD.encode([3u8; 32]);
    let real_keys = [("k", real.as_str())];
    let short = json!({ "kid": "k", "alg": "EdDSA", "signature": "AAAA" }).to_string();
    assert!(verified(root, &short, &real_keys).is_err());
}

#[test]
fn a_signed_root_that_is_not_json_is_refused() {
    use ed25519_dalek::{Signer, SigningKey};
    let signing = SigningKey::from_bytes(&[5; 32]);
    let public = STANDARD.encode(signing.verifying_key().to_bytes());
    let root = b"not json at all";
    let signature = json!({
        "kid": "r",
        "alg": "EdDSA",
        "signature": URL_SAFE_NO_PAD.encode(signing.sign(root).to_bytes()),
    })
    .to_string();
    assert_eq!(
        verified(root, &signature, &[("r", public.as_str())]).unwrap_err(),
        "The registry isn't JSON."
    );
}

#[test]
fn shard_paths_refuse_odd_characters_and_doubled_slashes() {
    assert!(!safe_path("index//a.json"));
    assert!(!safe_path("index/a b.json"));
    assert!(!safe_path("index/a.json?x=1"));
    assert!(!safe_path("index/a.txt"));
    assert!(safe_path("index/mcps/dev-tools_2.json"));
}

#[test]
fn pinned_files_refuse_queries_escapes_and_odd_owners() {
    let commit = "4adeee6732a12d1540f49a4d50a38ce8c97f9a53";
    assert!(pinned_file_url("o/r", commit, "a.md?x=1").is_none());
    assert!(pinned_file_url("o/r", commit, "a%2e%2e/b.md").is_none());
    assert!(pinned_file_url("o/r", commit, "a\\b.md").is_none());
    assert!(pinned_file_url("o/r", commit, "/a.md").is_none());
    assert!(pinned_file_url("o/r", commit, "a//b.md").is_none());
    assert!(pinned_file_url("o/r", commit, "").is_none());
    assert!(pinned_file_url("o/..", commit, "a.md").is_none());
    assert!(pinned_file_url("o r/x", commit, "a.md").is_none());
    assert!(pinned_file_url("solo", commit, "a.md").is_none());
    assert!(pinned_file_url("o/r", &commit.to_uppercase(), "a.md").is_some());
    assert!(pinned_file_url("o/r", &commit[..39], "a.md").is_none());
}

#[test]
fn search_reads_missing_fields_as_empty() {
    let item = json!({ "name": "Notes" });
    assert!(hit(&item, &[]));
    assert!(hit(&item, &["note".into()]));
    assert!(!hit(&item, &["maker".into()]));
}

#[test]
fn a_root_signed_by_a_carried_key_is_read_and_any_change_to_it_refused() {
    use ed25519_dalek::{Signer, SigningKey};
    let signing = SigningKey::from_bytes(&[9; 32]);
    let public = STANDARD.encode(signing.verifying_key().to_bytes());
    let other = STANDARD.encode(SigningKey::from_bytes(&[8; 32]).verifying_key().to_bytes());
    let root = br#"{"schema":3,"published_at":"2026-12-01T00:00:00Z"}"#;
    let signed = |kid: &str, bytes: &[u8]| {
        json!({
            "kid": kid,
            "alg": "EdDSA",
            "signature": format!("{}==", URL_SAFE_NO_PAD.encode(signing.sign(bytes).to_bytes())),
        })
        .to_string()
    };
    let keys = [
        ("old", other.as_str()),
        ("misty-registry-test", public.as_str()),
    ];
    let document = verified(root, &signed("misty-registry-test", root), &keys).unwrap();
    assert!(usable(&document));
    let mut tampered = root.to_vec();
    tampered[10] = b'4';
    assert_eq!(
        verified(&tampered, &signed("misty-registry-test", root), &keys).unwrap_err(),
        "The registry's signature doesn't match it."
    );
    assert_eq!(
        verified(root, &signed("old", root), &keys).unwrap_err(),
        "The registry's signature doesn't match it."
    );
    assert_eq!(
        verified(root, &signed("someone-else", root), &keys).unwrap_err(),
        "The registry isn't signed by a key Misty knows."
    );
}
