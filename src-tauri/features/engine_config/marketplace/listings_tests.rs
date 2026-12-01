#![allow(clippy::disallowed_methods)]

use super::*;

struct Env {
    _held: parking_lot::MutexGuard<'static, ()>,
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
}

impl Env {
    fn set(pairs: &[(&'static str, &std::path::Path)]) -> Self {
        let held = crate::support::HOME_ENV_LOCK.lock();
        let saved = pairs
            .iter()
            .map(|(key, value)| {
                let old = std::env::var_os(key);
                std::env::set_var(key, value);
                (*key, old)
            })
            .collect();
        Self { _held: held, saved }
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        for (key, value) in self.saved.drain(..) {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
}

fn write(path: &std::path::Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn item(id: &str) -> MarketItem {
    MarketItem {
        id: id.into(),
        name: id.split('@').next().unwrap().into(),
        description: String::new(),
        engine: "claude".into(),
        marketplace: id.split('@').nth(1).unwrap_or_default().into(),
        category: None,
        installed: false,
        enabled: false,
        installs: None,
        link: None,
        sign_in: None,
        stars: None,
        author: None,
    }
}

#[test]
fn claude_catalogs_fill_in_each_plugins_maker_and_link() {
    let dir = tempfile::Builder::new().prefix("misty-").tempdir().unwrap();
    let home = dir.path().join("claude");
    let elsewhere = dir.path().join("elsewhere");
    let _env = Env::set(&[("CLAUDE_CONFIG_DIR", &home)]);
    write(
        &home.join("plugins/known_marketplaces.json"),
        &serde_json::json!({
            "official": {"source": {"repo": "anthropics/plugins"}},
            "moved": {"installLocation": elsewhere.to_string_lossy(), "source": {"repo": "bad repo/x"}},
            "missing": {},
        })
        .to_string(),
    );
    write(
        &home.join("plugins/marketplaces/official/.claude-plugin/marketplace.json"),
        r#"{"plugins": [
            {"name": "linter", "source": "./plugins/linter", "author": {"name": "Ana"}},
            {"name": "site", "source": "./x", "homepage": "https://example.com/site"},
            {"name": "escape", "source": "../up"},
            {"source": "./nameless"}
        ]}"#,
    );
    write(
        &elsewhere.join(".claude-plugin/marketplace.json"),
        r#"{"plugins": [{"name": "far", "source": "./far", "homepage": "http://plain"}]}"#,
    );
    let mut items = vec![
        item("linter@official"),
        item("site@official"),
        item("escape@official"),
        item("far@moved"),
        item("unknown@official"),
    ];
    items[1].author = Some("Kept".into());
    claude_catalog_details(&mut items);
    assert_eq!(items[0].author.as_deref(), Some("Ana"));
    assert_eq!(
        items[0].link.as_deref(),
        Some("https://github.com/anthropics/plugins/tree/HEAD/plugins/linter")
    );
    assert_eq!(items[1].author.as_deref(), Some("Kept"));
    assert_eq!(items[1].link.as_deref(), Some("https://example.com/site"));
    assert_eq!(items[2].link, None);
    assert_eq!(items[3].link, None);
    assert_eq!(items[4].link, None);
}

#[test]
fn no_catalog_leaves_the_items_alone() {
    let dir = tempfile::Builder::new().prefix("misty-").tempdir().unwrap();
    let _env = Env::set(&[("CLAUDE_CONFIG_DIR", dir.path())]);
    let mut items = vec![item("a@b")];
    claude_catalog_details(&mut items);
    assert_eq!(items[0].link, None);
    write(&dir.path().join("plugins/known_marketplaces.json"), "[1]");
    claude_catalog_details(&mut items);
    assert_eq!(items[0].author, None);
}

#[test]
fn installed_gemini_extensions_are_read_from_its_folder() {
    let dir = tempfile::Builder::new().prefix("misty-").tempdir().unwrap();
    let gemini = dir.path().join("gemini");
    let _env = Env::set(&[("GEMINI_CLI_HOME", &gemini)]);
    write(
        &gemini.join("extensions/one/gemini-extension.json"),
        r#"{"name": "one", "description": "First"}"#,
    );
    write(
        &gemini.join("extensions/one/.gemini-extension-install.json"),
        r#"{"source": "https://github.com/a/one"}"#,
    );
    write(
        &gemini.join("extensions/bad/gemini-extension.json"),
        r#"{"name": "../bad"}"#,
    );
    write(&gemini.join("extensions/broken/gemini-extension.json"), "{");
    let found = installed_extensions("gemini");
    assert_eq!(found.len(), 1);
    assert_eq!(
        (
            found[0].name.as_str(),
            found[0].description.as_str(),
            found[0].source.as_deref()
        ),
        ("one", "First", Some("https://github.com/a/one"))
    );
    std::fs::remove_dir_all(&gemini).unwrap();
    assert!(installed_extensions("gemini").is_empty());
}

#[test]
fn repositories_and_folders_must_be_plain() {
    assert!(valid_repo("org/name.js"));
    for bad in ["org", "org/name/x", "/name", "org/na me", ""] {
        assert!(!valid_repo(bad), "{bad}");
    }
    assert!(valid_folder("plugins/a-b_c.d"));
    for bad in ["", "/abs", "a//b", "a/../b", "a/b c"] {
        assert!(!valid_folder(bad), "{bad}");
    }
}

#[test]
fn oversized_or_broken_catalogs_are_skipped() {
    let dir = tempfile::Builder::new().prefix("misty-").tempdir().unwrap();
    let path = dir.path().join("c.json");
    assert_eq!(read_json(&path), None);
    std::fs::write(&path, "not json").unwrap();
    assert_eq!(read_json(&path), None);
    std::fs::write(&path, r#"{"a": 1}"#).unwrap();
    assert_eq!(read_json(&path), Some(serde_json::json!({"a": 1})));
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(CATALOG_LIMIT + 1).unwrap();
    assert_eq!(read_json(&path), None);
}
