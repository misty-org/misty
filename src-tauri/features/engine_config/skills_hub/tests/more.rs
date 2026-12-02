use super::*;

fn code(error: &SkillError) -> &'static str {
    match error {
        SkillError::Coded(code, _) => code,
        SkillError::RateLimited(_) => "rate_limited",
        SkillError::Other(_) => "other",
    }
}

fn from_repo(directory: &str, owner: &str) -> Value {
    json!({
        "name": "Film maker",
        "description": "fallback description",
        "directory": directory,
        "repoOwner": owner,
        "repoName": "skills",
        "registry": { "id": "film", "category": "media" },
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_skill_installs_from_a_local_folder_and_syncs_to_its_engines() {
    let sandbox = Sandbox::new("install-local");
    let source = TestDir::new("install-local-source");
    let folder = write_skill(source.path(), "film", "product-film");
    fs::write(folder.join("notes.md"), "extra").unwrap();

    let done = install_skill_from(
        &from_repo("skills/film", "acme"),
        &["claude".to_string()],
        false,
        Some(folder.clone()),
    )
    .await
    .unwrap();
    let skill = done.get("skill").unwrap();
    assert_eq!(js_string(skill.get("id")), "acme/skills:skills/film");
    assert_eq!(js_string(skill.get("name")), "product-film");
    assert_eq!(js_string(skill.get("description")), "test skill");
    assert_eq!(js_string(skill.get("directory")), "film");
    assert_eq!(js_string(skill.get("registryId")), "film");
    assert_eq!(js_string(skill.get("registryCategory")), "media");
    assert_eq!(skill.get("managed"), Some(&json!(true)));
    assert!(managed_skill_path("film")
        .unwrap()
        .join("notes.md")
        .is_file());
    assert!(sandbox
        .home
        .path()
        .join(".claude/skills/film/SKILL.md")
        .is_file());
    assert_eq!(classify_target_skill("film", "claude"), "synced");

    let registry = read_registry();
    assert_eq!(registry.skills.len(), 1);

    let again = install_skill_from(
        &from_repo("skills/film", "acme"),
        &["claude".to_string()],
        false,
        Some(folder.clone()),
    )
    .await
    .unwrap();
    assert_eq!(again.get("ok"), Some(&json!(true)));
    assert_eq!(read_registry().skills.len(), 1);

    fs::write(
        managed_skill_path("film").unwrap().join("SKILL.md"),
        "edited",
    )
    .unwrap();
    let kept = install_skill_from(
        &from_repo("skills/film", "acme"),
        &[],
        false,
        Some(folder.clone()),
    )
    .await
    .unwrap_err();
    assert_eq!(code(&kept), "conflict");
    install_skill_from(
        &from_repo("skills/film", "acme"),
        &[],
        true,
        Some(folder.clone()),
    )
    .await
    .unwrap();

    let taken = install_skill_from(
        &from_repo("other/film", "someone-else"),
        &[],
        false,
        Some(folder),
    )
    .await
    .unwrap_err();
    assert_eq!(code(&taken), "conflict");
    assert!(taken.to_string().contains("acme/skills"));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_install_without_a_repository_skill_md_or_good_directory_is_refused() {
    let _sandbox = Sandbox::new("install-refused");
    let source = TestDir::new("install-refused-source");
    let empty = source.path().join("empty");
    fs::create_dir_all(&empty).unwrap();

    let no_repo = json!({ "directory": "film" });
    let error = install_skill_from(&no_repo, &[], false, Some(empty.clone()))
        .await
        .unwrap_err();
    assert_eq!(code(&error), "invalid_input");

    let bad_dir = install_skill_from(
        &from_repo("../film", "acme"),
        &[],
        false,
        Some(empty.clone()),
    )
    .await
    .unwrap_err();
    assert_eq!(bad_dir.to_string(), "Invalid skill directory");

    let no_marker = install_skill_from(&from_repo("film", "acme"), &[], false, Some(empty))
        .await
        .unwrap_err();
    assert_eq!(no_marker.to_string(), "The folder holds no SKILL.md");
}

#[test]
fn repositories_are_normalized_added_once_and_removed() {
    let _sandbox = Sandbox::new("repos");
    assert_eq!(list_repos().len(), default_repos().len());

    let added = add_repo(&json!({ "owner": " Acme ", "name": "skills" })).unwrap();
    assert_eq!(
        added["repo"],
        json!({"owner": "Acme", "name": "skills", "branch": crate::known_names::DEFAULT_BRANCH, "enabled": true})
    );
    add_repo(&json!({ "owner": "acme", "name": "SKILLS", "branch": "dev", "enabled": false }))
        .unwrap();
    let listed = list_repos();
    let acme: Vec<&Value> = listed
        .iter()
        .filter(|repo| js_string(repo.get("owner")).eq_ignore_ascii_case("acme"))
        .collect();
    assert_eq!(acme.len(), 1);
    assert_eq!(acme[0]["branch"], "dev");
    assert_eq!(acme[0]["enabled"], false);

    write_discover_cache("x", &[]).unwrap();
    remove_repo("ACME", "skills").unwrap();
    assert!(!list_repos()
        .iter()
        .any(|repo| js_string(repo.get("owner")).eq_ignore_ascii_case("acme")));
    assert!(!discover_cache_path().exists());

    for (input, message) in [
        (
            json!({ "owner": "", "name": "x" }),
            "Repository owner and name are required",
        ),
        (
            json!({ "owner": "-bad", "name": "x" }),
            "Repository owner and name may only contain letters, digits, '.', '_', or '-'",
        ),
        (
            json!({ "owner": "ok", "name": "x", "branch": "feat/x" }),
            "Repository branch contains unsupported characters",
        ),
    ] {
        assert_eq!(add_repo(&input).unwrap_err().to_string(), message);
    }
    assert!(owner_name_valid("a.b_c-d"));
    assert!(!owner_name_valid(&"a".repeat(101)));
}

#[tokio::test(flavor = "multi_thread")]
async fn discovery_answers_from_its_cache_or_with_nothing_when_no_repo_is_on() {
    let _sandbox = Sandbox::new("discover-cache");
    save_registry(&Registry {
        repos: vec![json!({ "owner": "acme", "name": "skills", "enabled": false })],
        skills: Vec::new(),
    })
    .unwrap();
    let none = discover_skills(false).await.unwrap();
    assert_eq!(none["skills"], json!([]));
    assert_eq!(none["cached"], false);

    save_registry(&Registry {
        repos: vec![json!({ "owner": "acme", "name": "skills" })],
        skills: Vec::new(),
    })
    .unwrap();
    let enabled: Vec<Value> = read_registry().repos.iter().map(normalize_repo).collect();
    let fingerprint = discover_fingerprint(&enabled);
    assert_eq!(
        fingerprint,
        format!("acme/skills@{}", crate::known_names::DEFAULT_BRANCH)
    );
    write_discover_cache(&fingerprint, &[json!({ "name": "cached-skill" })]).unwrap();
    let cached = discover_skills(false).await.unwrap();
    assert_eq!(cached["cached"], true);
    assert_eq!(cached["skills"][0]["name"], "cached-skill");
    assert!(read_discover_cache("other-fingerprint").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn update_checks_and_the_popular_list_answer_from_a_fresh_cache() {
    let _sandbox = Sandbox::new("caches");
    write_json(
        &updates_cache_path(),
        &json!({ "fingerprint": "", "checkedAt": now_ms(), "updates": { "a": 1 } }),
    )
    .unwrap();
    let updates = check_updates(false).await.unwrap();
    assert_eq!(updates["cached"], true);
    assert_eq!(updates["updates"], json!({ "a": 1 }));

    let skills: Vec<Value> = (0..5).map(|n| json!({ "name": format!("s{n}") })).collect();
    write_json(
        &popular_cache_path(),
        &json!({ "generatedAt": now_ms(), "skills": skills }),
    )
    .unwrap();
    let popular = fetch_popular_skills_sh(false, 2.0).await.unwrap();
    assert_eq!(popular["cached"], true);
    assert_eq!(popular["skills"].as_array().unwrap().len(), 2);
    let all = fetch_popular_skills_sh(false, 0.0).await.unwrap();
    assert_eq!(all["skills"].as_array().unwrap().len(), 5);
}

#[test]
fn a_cache_hits_only_when_fresh_for_the_same_fingerprint_and_shape() {
    let now = now_ms();
    let cached = json!({ "fingerprint": "f", "at": now, "list": [], "map": {} });
    assert!(cache_hit(&cached, "f", "at", 60_000, "list", false));
    assert!(!cache_hit(&cached, "f", "at", 60_000, "list", true));
    assert!(cache_hit(&cached, "f", "at", 60_000, "map", true));
    assert!(!cache_hit(&cached, "f", "at", 60_000, "map", false));
    assert!(!cache_hit(&cached, "g", "at", 60_000, "list", false));
    assert!(!cache_hit(&cached, "f", "at", 60_000, "missing", false));
    let stale = json!({ "fingerprint": "f", "at": now - 120_000, "list": [] });
    assert!(!cache_hit(&stale, "f", "at", 60_000, "list", false));
}

#[test]
fn search_entries_become_installable_skills() {
    let entry = parse_search_entry(&json!({
        "source": "vercel-labs/agent-skills",
        "skillId": "react-best-practices",
        "name": "React best practices",
        "installs": 1234,
    }))
    .unwrap();
    assert_eq!(
        entry["key"],
        "vercel-labs/agent-skills:react-best-practices"
    );
    assert_eq!(entry["directory"], "react-best-practices");
    assert_eq!(entry["repoOwner"], "vercel-labs");
    assert_eq!(
        entry["readmeUrl"],
        "https://github.com/vercel-labs/agent-skills"
    );
    assert_eq!(entry["installs"], 1234);

    let by_id =
        parse_search_entry(&json!({ "source": "a/b", "id": "a/b/x", "skillId": "x" })).unwrap();
    assert_eq!(by_id["key"], "a/b/x");
    assert_eq!(by_id["name"], "x");
    assert_eq!(by_id["installs"], 0);
    let bare = parse_search_entry(&json!({ "source": "a/b" })).unwrap();
    assert_eq!(bare["name"], "Skill");

    assert!(parse_search_entry(&json!({ "source": "skills.sh/x" })).is_none());
    assert!(parse_search_entry(&json!({ "source": "only-owner" })).is_none());
}

#[test]
fn discovered_skills_keep_the_last_copy_of_each_and_sort_by_name() {
    let skills = vec![
        json!({ "repoOwner": "a", "repoName": "r", "directory": "x", "name": "zeta", "v": 1 }),
        json!({ "repoOwner": "A", "repoName": "R", "directory": "X", "name": "zeta", "v": 2 }),
        json!({ "repoOwner": "a", "repoName": "r", "directory": "y", "name": "alpha" }),
    ];
    let kept = dedupe_skills(skills);
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[0]["name"], "alpha");
    assert_eq!(kept[1]["v"], 2);
    assert_eq!(normalize_skill_id("  Owner:Skill "), "owner-skill");
}
