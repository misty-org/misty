use super::*;

fn picked(var: &str) -> Value {
    serde_json::from_str(&std::env::var(var).unwrap_or_else(|_| panic!("set {var}")))
        .expect("JSON entry")
}

fn file_of(entry: &Value) -> RegistryFile {
    serde_json::from_value(entry["bundle"].clone()).expect("a bundle")
}

async fn engine_lists(engine: &str, name: &str) -> bool {
    let qualified = format!("{name}@{MARKETPLACE}");
    let out = marketplace::run_ok(
        engine,
        &["plugin", "list", "--json"],
        std::time::Duration::from_secs(60),
    )
    .await
    .unwrap_or_default();
    eprintln!(
        "{engine} plugin list: {}",
        out.replace(char::is_whitespace, "")
            .chars()
            .take(500)
            .collect::<String>()
    );
    out.contains(&qualified) || out.contains(&format!("\"{name}\""))
}

#[tokio::test]
#[ignore = "downloads an MCP server from npm and runs Claude Code and Codex in a throwaway HOME"]
async fn mcp_package_starts_with_its_key_from_the_root_env() {
    use crate::engine_config::mcp::add::{add_server, McpAddRequest, McpAddTarget};
    let _ = rustls::crypto::ring::default_provider().install_default();
    file_access::paths::isolate_for_tests();
    let home = PathBuf::from(std::env::var("HOME").unwrap());
    let file = write_mcp_keys(
        "brave-search",
        &[("BRAVE_API_KEY".into(), "misty's test key".into())],
    )
    .unwrap();
    assert!(
        PathBuf::from(&file).starts_with(home.join(".misty")),
        "the key stays under the root"
    );
    assert!(file.ends_with(".env/client/mcp/brave-search.env"));
    let program = crate::app::workers::program()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let target = || McpAddTarget::Stdio {
        command: program.clone(),
        args: vec![
            "env".into(),
            file.clone(),
            "npx".into(),
            "-y".into(),
            "@brave/brave-search-mcp-server@2.2.0".into(),
        ],
    };
    for engine in ["claude", "codex"] {
        add_server(McpAddRequest {
            engine: engine.into(),
            name: "brave-search".into(),
            target: target(),
            env: Vec::new(),
            headers: Vec::new(),
            scope: None,
        })
        .await
        .unwrap_or_else(|error| panic!("{engine} adds the server: {error:?}"));
    }
    let claude = marketplace::run_ok(
        "claude",
        &["mcp", "list"],
        std::time::Duration::from_secs(120),
    )
    .await
    .unwrap();
    eprintln!("claude mcp list: {claude}");
    assert!(
        claude.contains("brave-search") && claude.contains("Connected"),
        "Claude Code starts the server with its key"
    );
    let codex = marketplace::run_ok(
        "codex",
        &["mcp", "list"],
        std::time::Duration::from_secs(60),
    )
    .await
    .unwrap();
    eprintln!("codex mcp list: {codex}");
    assert!(codex.contains("brave-search"), "Codex has the server");
    let config = std::fs::read_to_string(home.join(".claude.json")).unwrap_or_default();
    assert!(
        !config.contains("misty's test key"),
        "the key never sits in the engine's config"
    );
}

#[tokio::test]
#[ignore = "reaches registry.mistysys.com and runs the installed engines in a throwaway HOME"]
async fn explore_installs_end_to_end() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    file_access::paths::isolate_for_tests();
    let home = PathBuf::from(std::env::var("HOME").unwrap());

    let sample: RegistryFile = serde_json::from_value(picked("MISTY_E2E_SAMPLE")).unwrap();
    let sound = blob(&sample, MAX_SAMPLE_BYTES)
        .await
        .expect("the sample downloads and matches");
    assert_eq!(sound.len() as u64, sample.size);

    let template = picked("MISTY_E2E_TEMPLATE");
    let text = registry_bundle_text(file_of(&template), None)
        .await
        .expect("the template reads");
    assert!(text.len() > 40, "the template has instructions");

    let skill = picked("MISTY_E2E_SKILL");
    let (owner, repo) = skill["source"]["repo"]
        .as_str()
        .unwrap()
        .split_once('/')
        .unwrap();
    let installed = crate::engine_config::skills_hub::install_from_folder(
        unpacked(&file_of(&skill)).await.expect("the skill unpacks"),
        json!({
            "name": skill["name"], "description": skill["description"],
            "directory": skill["source"]["path"], "repoOwner": owner, "repoName": repo,
            "repoBranch": skill["source"]["commit"],
        }),
        vec!["claude".into()],
    )
    .await
    .expect("the skill installs");
    let directory = installed
        .pointer("/skill/directory")
        .and_then(Value::as_str)
        .unwrap()
        .to_string();
    assert!(
        home.join(".claude/skills")
            .join(&directory)
            .join("SKILL.md")
            .is_file(),
        "Claude Code sees the skill"
    );
    crate::engine_config::skills_hub::uninstall(
        installed
            .pointer("/skill/id")
            .and_then(Value::as_str)
            .unwrap(),
    )
    .expect("the skill removes");
    assert!(
        !home.join(".claude/skills").join(&directory).exists(),
        "the skill is gone from Claude Code"
    );

    let plugin = picked("MISTY_E2E_PLUGIN");
    let engines: Vec<String> = std::env::var("MISTY_E2E_ENGINES")
        .unwrap_or_else(|_| "claude,codex".into())
        .split(',')
        .map(str::to_string)
        .collect();
    let request = PluginRequest {
        id: plugin["id"].as_str().unwrap().into(),
        description: plugin["description"].as_str().unwrap_or("").into(),
        repo: plugin["source"]["repo"].as_str().unwrap().into(),
        commit: plugin["source"]["commit"].as_str().unwrap().into(),
        path: plugin["source"]["path"].as_str().unwrap().into(),
        bundle: file_of(&plugin),
        native: engines.clone(),
        skill_targets: vec!["agy".into()],
        accept: None,
    };
    let (name, outcome) = place_plugin(&request).await.expect("the plugin installs");
    let PluginOutcome::Installed { placed } = outcome else {
        panic!("an engine asked to run a command for this plugin; pick one without");
    };
    for engine in &engines {
        assert!(
            placed
                .iter()
                .any(|one| &one.engine == engine && one.how == "plugin"),
            "{engine} took the plugin"
        );
        assert!(engine_lists(engine, &name).await, "{engine} lists {name}");
    }
    if plugin["includes"]["skills"].as_u64().unwrap_or(0) > 0 {
        let skills = marketplace_dir()
            .unwrap()
            .join("plugins")
            .join(&request.id)
            .join("skills");
        let laid_out = std::fs::read_dir(&skills)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter(|entry| entry.path().join("SKILL.md").is_file())
            .count();
        eprintln!("{} skills laid out under {}", laid_out, skills.display());
        assert!(
            laid_out > 0,
            "the plugin's skills sit where the engines find them"
        );
        let elsewhere = placed
            .iter()
            .find(|one| one.engine == "agy")
            .map(|one| one.skills.len())
            .unwrap_or(0);
        assert_eq!(
            elsewhere, laid_out,
            "every skill reached the engine without plugins"
        );
    }
    unplace_plugin(&request.id, &name, &placed)
        .await
        .expect("the plugin removes");
    for engine in &engines {
        assert!(
            !engine_lists(engine, &name).await,
            "{engine} no longer lists {name}"
        );
    }
}

#[test]
fn a_plugin_of_loose_skills_is_laid_out_where_engines_find_them() {
    let scratch = std::env::temp_dir().join(format!("misty-gather-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    let write = |path: &Path, text: &str| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };

    let root = scratch.join("root");
    write(
        &root.join("SKILL.md"),
        "---\nname: beautiful-article\ndescription: x\n---\nBody",
    );
    write(&root.join("references/types.md"), "types");
    write(&root.join("LICENSE"), "MIT");
    let mut manifest = Value::Null;
    assert!(gather_skills(&root, &mut manifest, "fallback").unwrap());
    assert!(root.join("skills/beautiful-article/SKILL.md").is_file());
    assert!(root
        .join("skills/beautiful-article/references/types.md")
        .is_file());
    assert!(!root.join("SKILL.md").exists());

    let loose = scratch.join("loose");
    write(&loose.join("matlab-one/SKILL.md"), "one");
    write(&loose.join("matlab-two/SKILL.md"), "two");
    write(&loose.join("LICENSE"), "MIT");
    let mut manifest = Value::Null;
    assert!(gather_skills(&loose, &mut manifest, "fallback").unwrap());
    assert!(loose.join("skills/matlab-one/SKILL.md").is_file());
    assert!(loose.join("skills/matlab-two/SKILL.md").is_file());
    assert!(loose.join("LICENSE").is_file());

    let declared = scratch.join("declared");
    write(&declared.join(".claude-plugin/plugin.json"), "{}");
    write(&declared.join("remove-marks/SKILL.md"), "skill");
    let mut manifest = json!({ "name": "remove-marks", "skills": "./" });
    assert!(gather_skills(&declared, &mut manifest, "fallback").unwrap());
    assert!(declared.join("skills/remove-marks/SKILL.md").is_file());
    assert!(manifest.get("skills").is_none());

    let nested = scratch.join("nested");
    write(&nested.join(".claude-plugin/plugin.json"), "{}");
    write(&nested.join(".claude/skills/mnemos/SKILL.md"), "skill");
    let mut manifest = json!({ "name": "mnemos" });
    assert!(gather_skills(&nested, &mut manifest, "fallback").unwrap());
    assert!(nested.join("skills/mnemos/SKILL.md").is_file());

    let standard = scratch.join("standard");
    write(&standard.join("skills/a/SKILL.md"), "a");
    let mut manifest = json!({ "name": "standard" });
    assert!(!gather_skills(&standard, &mut manifest, "fallback").unwrap());
    assert_eq!(manifest, json!({ "name": "standard" }));

    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
fn keys_are_quoted_for_the_shell() {
    assert_eq!(quoted("a'b c"), "'a'\\''b c'");
    assert!(env_name("BRAVE_API_KEY"));
    assert!(!env_name("brave"));
    assert!(!env_name("A=B"));
}
