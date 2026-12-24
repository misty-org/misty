use super::*;
use misty_cef::bot_network_lock::BotBrowseMode;
use misty_cef::bot_profile::{BotSiteState, SealedBotCookie};

#[test]
fn bot_sites_crud_and_network_lock_sync_work_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("misty.db"));

    assert!(list_sites_in_store(&store, "acct_1", "study_bot", None)
        .unwrap()
        .is_empty());

    upsert_site_status(
        &store,
        "acct_1",
        "study_bot",
        "https://campus.example.edu",
        "my_sites",
        "signed_in",
    )
    .unwrap();
    let sites = set_click_allowed_in_store(
        &store,
        "acct_1",
        "study_bot",
        "https://campus.example.edu",
        true,
    )
    .unwrap();
    assert_eq!(sites.len(), 1);
    assert_eq!(sites[0].origin, "https://campus.example.edu");
    assert_eq!(sites[0].status, "signed_in");
    assert!(sites[0].click_allowed);

    // Syncs opt-in clicking to BotNetworkLockRegistry for the Bot's agent tab.
    let reg = BotNetworkLockRegistry::default();
    let tab = misty_cef::tab::TabSnapshot {
        id: "tab-study-1".into(),
        target_id: "t1".into(),
        url: "https://campus.example.edu/courses".into(),
        title: "Courses".into(),
        profile_id: "private-bot-study_bot".into(),
        scope_id: "bot:study_bot".into(),
        bounds: TabBounds::default(),
        visible: true,
        loading: false,
        can_go_back: false,
        can_go_forward: false,
        zoom_level: 0.0,
        muted: false,
        devtools_open: false,
        is_agent_tab: true,
        human_in_control: false,
    };
    sync_bot_network_lock(&reg, std::slice::from_ref(&tab), "study_bot", &sites);
    let policy = reg.get_policy("tab-study-1").unwrap();
    assert!(matches!(policy.mode, BotBrowseMode::PerSiteClick { .. }));
    assert!(policy.click_enabled_for_host("campus.example.edu"));

    // Turning click_allowed off returns the tab to strict LookOnly mode.
    let off = set_click_allowed_in_store(
        &store,
        "acct_1",
        "study_bot",
        "https://campus.example.edu",
        false,
    )
    .unwrap();
    sync_bot_network_lock(&reg, &[tab], "study_bot", &off);
    let policy_off = reg.get_policy("tab-study-1").unwrap();
    assert_eq!(policy_off.mode, BotBrowseMode::LookOnly);
    assert!(!policy_off.click_enabled_for_host("campus.example.edu"));
}

#[test]
fn clear_origin_removes_only_target_origin_from_sealed_vault() {
    let dir = tempfile::tempdir().unwrap();
    let vault = BotProfileVault::new(dir.path());
    let master_key = [0x5Au8; 32];
    let kind = BotBrowserProfileKind::MySites {
        bot_id: "study_bot".into(),
    };
    let state = BotSiteState {
        cookies: vec![
            SealedBotCookie {
                name: "sess_a".into(),
                value: "secret-a".into(),
                domain: ".campus.example.edu".into(),
                path: "/".into(),
                secure: true,
                http_only: true,
                expires: None,
                same_site: "lax".into(),
            },
            SealedBotCookie {
                name: "sess_b".into(),
                value: "secret-b".into(),
                domain: ".library.example.org".into(),
                path: "/".into(),
                secure: true,
                http_only: true,
                expires: None,
                same_site: "lax".into(),
            },
        ],
        local_storage: HashMap::from([
            (
                "https://campus.example.edu".into(),
                HashMap::from([("k".into(), "v".into())]),
            ),
            (
                "https://library.example.org".into(),
                HashMap::from([("k2".into(), "v2".into())]),
            ),
        ]),
    };
    vault.save_state(&kind, &master_key, &state).unwrap();

    clear_origin_in_vault(
        &vault,
        &master_key,
        "study_bot",
        "https://campus.example.edu",
        "campus.example.edu",
    )
    .unwrap();

    let remaining = vault.load_state(&kind, &master_key).unwrap();
    assert_eq!(remaining.cookies.len(), 1);
    assert_eq!(remaining.cookies[0].name, "sess_b");
    assert!(!remaining
        .local_storage
        .contains_key("https://campus.example.edu"));
    assert!(remaining
        .local_storage
        .contains_key("https://library.example.org"));
}

#[test]
fn persist_cookies_to_vault_seals_and_reloads_signins_across_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let master_key = [0x33u8; 32];
    let kind = BotBrowserProfileKind::MySites {
        bot_id: "study_bot".into(),
    };

    let initial_vault = BotProfileVault::new(dir.path());
    initial_vault
        .save_state(
            &kind,
            &master_key,
            &BotSiteState {
                cookies: Vec::new(),
                local_storage: HashMap::from([(
                    "https://campus.example.edu".to_owned(),
                    HashMap::from([("prefs".to_owned(), "compact".to_owned())]),
                )]),
            },
        )
        .unwrap();

    let live = vec![SealedBotCookie {
        name: "session_id".into(),
        value: "live-cookie-token".into(),
        domain: ".campus.example.edu".into(),
        path: "/".into(),
        secure: true,
        http_only: true,
        expires: Some(1_900_000_000),
        same_site: "lax".into(),
    }];
    persist_cookies_to_vault(&initial_vault, &master_key, "study_bot", Some(live.clone())).unwrap();

    // Calling with None (e.g. CEF offline) preserves existing sealed cookies cleanly.
    persist_cookies_to_vault(&initial_vault, &master_key, "study_bot", None).unwrap();

    // Simulate restart with a fresh BotProfileVault instance.
    let restarted_vault = BotProfileVault::new(dir.path());
    let reloaded = restarted_vault.load_state(&kind, &master_key).unwrap();
    assert_eq!(reloaded.cookies, live);
    assert_eq!(
        reloaded
            .local_storage
            .get("https://campus.example.edu")
            .and_then(|m| m.get("prefs"))
            .map(String::as_str),
        Some("compact")
    );
}

#[test]
fn signin_detection_blocks_screenshot_capture_on_login_and_password_pages() {
    assert!(is_signin_page_url(
        "tab-1",
        "https://accounts.google.com/v3/signin?continue=foo",
        false
    ));
    assert!(is_signin_page_url(
        "tab-1",
        "https://campus.example.edu/login",
        false
    ));
    assert!(is_signin_page_url(
        "tab-1",
        "https://campus.example.edu/portal",
        true
    ));
    assert!(!is_signin_page_url(
        "tab-1",
        "https://campus.example.edu/courses/cs101",
        false
    ));
    assert_eq!(
        sanitize_watch_url("https://campus.example.edu/login?token=secret#frag", true),
        "https://campus.example.edu/login"
    );
}
