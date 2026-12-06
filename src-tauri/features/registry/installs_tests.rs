use std::path::Path;

use super::*;

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("misty-installs-")
        .tempdir()
        .unwrap()
}

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn the_marketplace_lists_every_plugin_with_a_name() {
    let dir = scratch();
    let root = dir.path();
    put(
        &root.join("plugins/b-tools/.claude-plugin/plugin.json"),
        r#"{ "name": "b-tools", "description": "B" }"#,
    );
    put(
        &root.join("plugins/a-kit/.claude-plugin/plugin.json"),
        r#"{ "name": "a-kit" }"#,
    );
    put(
        &root.join("plugins/nameless/.claude-plugin/plugin.json"),
        "{}",
    );
    put(
        &root.join("plugins/broken/.claude-plugin/plugin.json"),
        "not json",
    );

    write_marketplace(root).unwrap();

    let written: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join(".claude-plugin/marketplace.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(written["name"], MARKETPLACE);
    assert_eq!(
        written["plugins"],
        json!([
            { "name": "a-kit", "source": "./plugins/a-kit", "description": null },
            { "name": "b-tools", "source": "./plugins/b-tools", "description": "B" },
        ])
    );

    let empty = scratch();
    write_marketplace(empty.path()).unwrap();
    let written: Value = serde_json::from_str(
        &std::fs::read_to_string(empty.path().join(".claude-plugin/marketplace.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(written["plugins"], json!([]));
}

#[test]
fn a_copied_tree_leaves_the_unpack_mark_behind() {
    let dir = scratch();
    let from = dir.path().join("from");
    put(&from.join("skills/a/SKILL.md"), "a");
    put(&from.join(".misty-unpacked"), "");
    put(&from.join("README.md"), "r");

    copy_tree(&from, &dir.path().join("to")).unwrap();

    let to = dir.path().join("to");
    assert_eq!(
        std::fs::read_to_string(to.join("skills/a/SKILL.md")).unwrap(),
        "a"
    );
    assert!(to.join("README.md").is_file());
    assert!(!to.join(".misty-unpacked").exists());
}

#[test]
fn declared_paths_never_climb_out_of_the_plugin() {
    assert_eq!(relative("./skills/a"), Some(PathBuf::from("skills/a")));
    assert_eq!(relative("../escape"), None);
    assert_eq!(relative("/etc"), None);
    assert!(plain("my-skill_2.0"));
    for odd in ["", "-flag", ".hidden", "a/b", "a b", &"x".repeat(121)] {
        assert!(!plain(odd), "{odd:?}");
    }
}

#[test]
fn a_skill_is_named_by_its_front_matter_or_its_fallback() {
    let dir = scratch();
    put(
        &dir.path().join("quoted/SKILL.md"),
        "---\ndescription: x\nname: \"pdf-tools\"\n---\nbody",
    );
    put(
        &dir.path().join("odd/SKILL.md"),
        "---\nname: ../evil\n---\nbody",
    );
    put(&dir.path().join("bare/SKILL.md"), "no front matter");

    assert_eq!(skill_name(&dir.path().join("quoted"), "fb"), "pdf-tools");
    assert_eq!(skill_name(&dir.path().join("odd"), "fb"), "fb");
    assert_eq!(skill_name(&dir.path().join("bare"), "fb"), "fb");
    assert_eq!(skill_name(&dir.path().join("missing"), "fb"), "fb");
}

#[test]
fn skills_are_found_a_few_folders_down_but_not_in_hidden_ones() {
    let dir = scratch();
    let root = dir.path();
    put(&root.join("a/SKILL.md"), "");
    put(&root.join("x/y/b/SKILL.md"), "");
    put(&root.join("node_modules/c/SKILL.md"), "");
    put(&root.join(".git/d/SKILL.md"), "");
    put(&root.join("1/2/3/4/5/deep/SKILL.md"), "");

    let found: Vec<String> = skill_folders(root)
        .into_iter()
        .map(|path| {
            path.strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(found, vec!["a", "x/y/b"]);
    assert_eq!(engine_name("claude"), Some("claude"));
    assert_eq!(engine_name("agy"), Some("agy"));
    assert_eq!(engine_name("cursor"), None);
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
    let file = PathBuf::from(&written);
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
