#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use serde_json::{json, Value};

use super::*;

const PROMPT: &str = "You design calm interfaces.";

fn hash(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

fn manifest() -> Value {
    json!({
        "schemaVersion": 1,
        "providerId": PROVIDER_ID,
        "displayName": "Agency agents",
        "sourceUrl": SOURCE_URL,
        "sourceRevision": SOURCE_REVISION,
        "license": "MIT",
        "divisionCount": 2,
        "agentCount": 1,
        "divisions": [
            {"id": "testing", "order": 2, "count": 0, "icon": null, "color": null, "label": {"en": "Testing"}},
            {"id": "design", "order": 1, "count": 1, "icon": "pen", "color": "blue", "label": {"en": "Design"}}
        ]
    })
}

fn agent(id: &str, path: &str, prompt_hash: &str) -> Value {
    json!({
        "id": id,
        "providerId": PROVIDER_ID,
        "divisionId": "design",
        "sourceRevision": SOURCE_REVISION,
        "promptPath": path,
        "promptHash": prompt_hash,
        "name": {"en": "UI designer"},
        "description": {"en": "Designs screens"},
        "emoji": "🎨",
        "vibe": "Quiet"
    })
}

fn agents(list: Vec<Value>) -> Value {
    json!({"schemaVersion": 1, "agents": list})
}

fn pack(files: &[(&str, Vec<u8>)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let mut builder = tar::Builder::new(Vec::new());
    for (name, bytes) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(&mut header, name, bytes.as_slice())
            .unwrap();
    }
    let tarred = builder.into_inner().unwrap();
    let packed = zstd::stream::encode_all(tarred.as_slice(), 0).unwrap();
    let path = dir.path().join(ARCHIVE);
    std::fs::write(&path, packed).unwrap();
    file_access::allow_bundled_resources(dir.path());
    (dir, path)
}

fn catalog_of(
    manifest: &Value,
    agents: &Value,
    extra: &[(&str, Vec<u8>)],
) -> (tempfile::TempDir, PathBuf) {
    let mut files = vec![
        ("manifest.json", serde_json::to_vec(manifest).unwrap()),
        ("agents.json", serde_json::to_vec(agents).unwrap()),
    ];
    files.extend(extra.iter().map(|(name, bytes)| (*name, bytes.clone())));
    pack(&files)
}

fn good() -> (tempfile::TempDir, PathBuf) {
    catalog_of(
        &manifest(),
        &agents(vec![agent(
            "agency-agents:design/ui",
            "design/ui.md",
            &hash(PROMPT),
        )]),
        &[("design/ui.md", PROMPT.as_bytes().to_vec())],
    )
}

fn load_error(manifest: &Value, agents: &Value) -> String {
    let (_dir, path) = catalog_of(manifest, agents, &[]);
    load_catalog(path).unwrap_err()
}

#[test]
fn a_catalog_shows_its_divisions_in_order_and_its_personas() {
    let (_dir, path) = good();
    let loaded = load_catalog(path).unwrap();
    let view = serde_json::to_value(build_catalog_view(&loaded)).unwrap();
    assert_eq!(view["provider"]["id"], PROVIDER_ID);
    assert_eq!(view["provider"]["displayName"], "Agency agents");
    assert_eq!(view["provider"]["license"], "MIT");
    assert_eq!(view["divisions"][0]["id"], "design");
    assert_eq!(view["divisions"][0]["label"], "Design");
    assert_eq!(view["divisions"][1]["id"], "testing");
    assert_eq!(view["agents"][0]["name"], "UI designer");
    assert_eq!(view["agents"][0]["icon"], "🎨");
    assert_eq!(view["agents"][0]["vibe"], "Quiet");
    assert_eq!(view["agents"][0]["color"], Value::Null);
}

#[test]
fn a_persona_prompt_is_read_and_checked_against_its_hash() {
    let (_dir, path) = good();
    let loaded = load_catalog(path).unwrap();
    let (agent, prompt) = resolve_prompt(&loaded, "agency-agents:design/ui").unwrap();
    assert_eq!(agent.id, "agency-agents:design/ui");
    assert_eq!(prompt, PROMPT);
    assert_eq!(
        resolve_prompt(&loaded, "agency-agents:design/none").unwrap_err(),
        "There's no persona `agency-agents:design/none`."
    );
    assert!(resolve_prompt(&loaded, "design/ui").is_err());
}

#[test]
fn a_prompt_that_is_missing_empty_not_text_or_changed_is_refused() {
    let list = vec![
        agent("agency-agents:a", "a.md", &hash(PROMPT)),
        agent("agency-agents:b", "b.md", &hash("  ")),
        agent("agency-agents:c", "c.md", "00"),
        agent("agency-agents:d", "d.md", "00"),
    ];
    let mut manifest = manifest();
    manifest["agentCount"] = json!(4);
    let (_dir, path) = catalog_of(
        &manifest,
        &agents(list),
        &[
            ("b.md", b"  ".to_vec()),
            ("c.md", b"changed".to_vec()),
            ("d.md", vec![0xff, 0xfe]),
        ],
    );
    let loaded = load_catalog(path).unwrap();
    assert_eq!(
        resolve_prompt(&loaded, "agency-agents:a").unwrap_err(),
        "Couldn't read the persona's prompt: it isn't in the catalog."
    );
    assert_eq!(
        resolve_prompt(&loaded, "agency-agents:b").unwrap_err(),
        "The persona `agency-agents:b` has an empty prompt."
    );
    assert_eq!(
        resolve_prompt(&loaded, "agency-agents:c").unwrap_err(),
        "The persona `agency-agents:c` doesn't match the bundled pack."
    );
    assert_eq!(
        resolve_prompt(&loaded, "agency-agents:d").unwrap_err(),
        "Couldn't read the persona's prompt: it isn't text."
    );
}

#[test]
fn a_catalog_from_elsewhere_or_of_another_version_is_refused() {
    let list = agents(vec![agent("agency-agents:design/ui", "design/ui.md", "00")]);
    let mut newer = manifest();
    newer["schemaVersion"] = json!(2);
    assert_eq!(
        load_error(&newer, &list),
        "This persona catalog's version isn't supported."
    );
    for (field, value) in [
        ("providerId", "other"),
        ("sourceUrl", "https://example.com"),
        ("sourceRevision", "abc"),
        ("license", "GPL"),
    ] {
        let mut changed = manifest();
        changed[field] = json!(value);
        assert_eq!(
            load_error(&changed, &list),
            "This persona catalog's source or license isn't the bundled one."
        );
    }
    let mut miscounted = manifest();
    miscounted["agentCount"] = json!(3);
    assert_eq!(
        load_error(&miscounted, &list),
        "The persona catalog's counts don't match."
    );
}

#[test]
fn entries_that_climb_out_repeat_or_belong_elsewhere_are_refused() {
    let mut two = manifest();
    two["agentCount"] = json!(2);
    let twice = agents(vec![
        agent("agency-agents:x", "x.md", "00"),
        agent("agency-agents:x", "y.md", "00"),
    ]);
    assert_eq!(
        load_error(&two, &twice),
        "The catalog entry `agency-agents:x` isn't valid."
    );
    let mut strange = agent("agency-agents:x", "x.md", "00");
    strange["divisionId"] = json!("nowhere");
    assert_eq!(
        load_error(&manifest(), &agents(vec![strange])),
        "The catalog entry `agency-agents:x` isn't valid."
    );
    assert!(load_error(
        &manifest(),
        &agents(vec![agent("agency-agents:x", "../x.md", "00")])
    )
    .starts_with("Unsafe prompt path"));
    assert!(
        load_error(&manifest(), &agents(vec![agent("someone:x", "x.md", "00")]))
            .starts_with("A persona's id")
    );
}

#[test]
fn a_catalog_missing_a_file_or_holding_bad_json_says_which() {
    let (_dir, path) = pack(&[("manifest.json", serde_json::to_vec(&manifest()).unwrap())]);
    assert_eq!(
        load_catalog(path).unwrap_err(),
        "Couldn't read catalog entries: it isn't in the catalog."
    );
    let (_dir, path) = pack(&[
        ("manifest.json", b"{".to_vec()),
        ("agents.json", b"{}".to_vec()),
    ]);
    assert!(load_catalog(path)
        .unwrap_err()
        .starts_with("The catalog manifest isn't valid"));
    let dir = tempfile::tempdir().unwrap();
    let broken = dir.path().join(ARCHIVE);
    std::fs::write(&broken, b"not zstd").unwrap();
    file_access::allow_bundled_resources(dir.path());
    assert!(load_catalog(broken)
        .unwrap_err()
        .starts_with("Couldn't read the persona catalog"));
}

#[test]
fn unsafe_relative_paths_are_named_in_the_refusal() {
    for value in ["", " a", "a\\b", "c:/x", "./a", "a/../b"] {
        assert_eq!(
            validate_safe_relative_path(value, "thing").unwrap_err(),
            format!("Unsafe thing `{value}`.")
        );
    }
    assert!(validate_safe_relative_path("a/b.md", "thing").is_ok());
}

#[test]
fn the_archive_is_looked_for_in_the_resources_first_and_beside_the_program() {
    let root = Path::new("/resources");
    let candidates = archive_candidates(Some(root));
    assert_eq!(candidates[0], root.join(CATALOG_DIR).join(ARCHIVE));
    assert!(candidates.len() >= 2);
    assert!(candidates.iter().all(|path| path.ends_with(ARCHIVE)));
    assert!(!archive_candidates(None).contains(&root.join(CATALOG_DIR).join(ARCHIVE)));
}
