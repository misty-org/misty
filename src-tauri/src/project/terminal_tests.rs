use tauri::{test::MockRuntime, Manager};

use super::*;
use crate::app::runtime::MistyRuntime;

const ACCOUNT: &str = "acct-terminal";

struct Fixture {
    app: tauri::App<MockRuntime>,
    _data: tempfile::TempDir,
    folder: std::path::PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let data = tempfile::tempdir().unwrap();
        let app = tauri::test::mock_builder()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        app.manage(MistyRuntime::new_with_data_root(Some(
            data.path().to_path_buf(),
        )));
        for label in ["window-31", "window-32", "window-39", "settings"] {
            tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
                .build()
                .unwrap();
        }
        let folder = data.path().join("project");
        std::fs::create_dir_all(&folder).unwrap();
        let folder = folder.canonicalize().unwrap();
        let store = app.state::<MistyRuntime>().environment.store();
        crate::engines::store::add_project(&store, ACCOUNT, &folder.to_string_lossy()).unwrap();
        Self {
            app,
            _data: data,
            folder,
        }
    }

    fn webview(&self, label: &str) -> tauri::Webview<MockRuntime> {
        self.app.get_webview(label).unwrap()
    }
}

#[tokio::test]
async fn a_terminal_opens_only_in_a_linked_folder_of_a_profile_window() {
    let fixture = Fixture::new();
    let open_in = |label: &str, id: &str, folder: String| {
        project_terminal_open(
            fixture.app.handle().clone(),
            fixture.webview(label),
            ACCOUNT.into(),
            id.into(),
            folder,
            80,
            24,
            None,
            None,
            None,
            None,
            None,
        )
    };
    let folder = fixture.folder.to_string_lossy().into_owned();
    let restore = |label: &str, id: &str| {
        project_terminal_open(
            fixture.app.handle().clone(),
            fixture.webview(label),
            ACCOUNT.into(),
            id.into(),
            folder.clone(),
            80,
            24,
            Some(true),
            Some(true),
            None,
            None,
            None,
        )
    };
    assert_eq!(restore("window-31", "gone").await.unwrap_err(), GONE);
    assert_eq!(
        open_in("window-31", "mode-terminal-private", folder.clone())
            .await
            .unwrap_err(),
        ELSEWHERE
    );
    assert_eq!(
        open_in("settings", "t-1", folder.clone())
            .await
            .unwrap_err(),
        "Only a profile's window can do this."
    );
    assert_eq!(
        open_in("window-31", "", folder.clone()).await.unwrap_err(),
        "That isn't a terminal."
    );
    assert_eq!(
        open_in("window-31", &"x".repeat(129), folder.clone())
            .await
            .unwrap_err(),
        "That isn't a terminal."
    );
    assert_eq!(
        open_in("window-31", "t-1", "/elsewhere".into())
            .await
            .unwrap_err(),
        "That path isn't in a linked folder."
    );
    let file = fixture.folder.join("note.txt");
    std::fs::write(&file, b"x").unwrap();
    assert_eq!(
        open_in("window-31", "t-1", file.to_string_lossy().into_owned())
            .await
            .unwrap_err(),
        "That folder is gone."
    );

    tracked().insert(
        "t-taken".into(),
        Tracked {
            window: "window-32".into(),
            account: ACCOUNT.into(),
            folder: fixture.folder.clone(),
            mode: None,
            expected: 0,
            text: Utf8Stream::default(),
            catching_up: false,
            tui_detached: false,
        },
    );
    assert_eq!(
        restore("window-31", "t-taken").await.unwrap_err(),
        ELSEWHERE
    );
    assert_eq!(
        project_terminal_write(fixture.webview("window-31"), "t-taken".into(), "x".into())
            .await
            .unwrap_err(),
        ELSEWHERE
    );
    assert_eq!(
        project_terminal_close(fixture.webview("window-31"), "t-taken".into())
            .await
            .unwrap_err(),
        ELSEWHERE
    );
    assert_eq!(
        project_terminal_write(fixture.webview("window-31"), "t-none".into(), "x".into())
            .await
            .unwrap_err(),
        GONE
    );
    assert!(
        project_terminal_resize(fixture.webview("window-31"), "t-none".into(), 100, 40, None)
            .await
            .is_ok()
    );
    close_window("window-32");
    assert!(!tracked().contains_key("t-taken"));
    let info = project_terminal_host_info(fixture.webview("window-31")).unwrap();
    assert_eq!(info.platform, std::env::consts::OS);
    assert!(!info.shell_path.is_empty());
}

#[tokio::test]
async fn mode_tabs_only_recover_in_their_original_window_and_space() {
    let _serial = crate::browser::app_windows::TEST_WINDOWS.lock().await;
    use crate::agents::run_control::windows::note_window;
    use crate::browser::app_windows::{forget_current, set_current, WindowState};

    let fixture = Fixture::new();
    let window = "window-31";
    let scope = serde_json::json!([ACCOUNT, "profile", "window-id", "space-a"]).to_string();
    let visit = |space: &str| {
        set_current(
            window,
            WindowState {
                profile: "profile".into(),
                window_id: "window-id".into(),
                space: Some(space.into()),
            },
        );
    };
    visit("space-a");
    note_window(window, ACCOUNT);
    let id = "mode-terminal-scope-test";
    let owner = ModeOwner::checked(window, &scope).await.unwrap();
    let mut replay = Pending::default();
    replay.push(Some(owner.clone()), "\"private\"".into());
    note_window(window, "");
    assert!(!owner.matches(window));
    assert_eq!(replay.take(window), None);
    note_window(window, "other");
    assert!(!owner.matches(window));
    note_window(window, ACCOUNT);
    assert!(owner.matches(window));
    let mut pending = Pending::default();
    pending.push(Some(owner.clone()), "\"private\"".into());
    pending.push(None, "\"legacy\"".into());
    tracked().insert(
        id.into(),
        Tracked {
            window: window.into(),
            account: ACCOUNT.into(),
            folder: fixture.folder.clone(),
            mode: Some(owner),
            expected: 0,
            text: Utf8Stream::default(),
            catching_up: false,
            tui_detached: false,
        },
    );
    let listed = project_terminal_list(fixture.webview(window), Some(scope.clone()))
        .await
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, id);
    assert_eq!(
        project_terminal_open(
            fixture.app.handle().clone(),
            fixture.webview(window),
            ACCOUNT.into(),
            id.into(),
            fixture.folder.to_string_lossy().into_owned(),
            80,
            24,
            None,
            None,
            Some(scope.clone()),
            None,
            None,
        )
        .await
        .unwrap_err(),
        ELSEWHERE
    );
    visit("space-b");
    assert_eq!(pending.take(window).as_deref(), Some("[\"legacy\"]"));
    let other = serde_json::json!([ACCOUNT, "profile", "window-id", "space-b"]).to_string();
    assert_eq!(
        project_terminal_scrollback(
            fixture.app.handle().clone(),
            fixture.webview(window),
            other.clone(),
            id.into()
        )
        .await
        .unwrap_err(),
        ELSEWHERE
    );
    assert_eq!(
        project_terminal_label(
            fixture.webview(window),
            other.clone(),
            id.into(),
            "other".into()
        )
        .await
        .unwrap_err(),
        ELSEWHERE
    );
    assert!(
        project_terminal_list(fixture.webview(window), Some(other.clone()))
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        project_terminal_open(
            fixture.app.handle().clone(),
            fixture.webview(window),
            ACCOUNT.into(),
            id.into(),
            fixture.folder.to_string_lossy().into_owned(),
            80,
            24,
            Some(true),
            Some(true),
            Some(other),
            None,
            None,
        )
        .await
        .unwrap_err(),
        ELSEWHERE
    );
    assert_eq!(
        project_terminal_write(fixture.webview(window), id.into(), "x".into())
            .await
            .unwrap_err(),
        ELSEWHERE
    );
    assert_eq!(
        project_terminal_close(fixture.webview(window), id.into())
            .await
            .unwrap_err(),
        ELSEWHERE
    );
    tracked().remove(id);
    forget_current(window);
    note_window(window, "");
}

#[test]
fn mode_pane_labels_are_plain_text_and_can_be_cleared() {
    assert_eq!(pane_label("  server  ").unwrap().as_deref(), Some("server"));
    assert_eq!(pane_label("  ").unwrap(), None);
    assert!(pane_label("multiple\nlines").is_err());
    assert!(pane_label(&"x".repeat(81)).is_err());
}

#[test]
fn a_terminal_gets_the_engines_folders_and_a_utf8_locale() {
    assert!(!locale().is_empty());
    assert!(!shell().is_empty());
    assert_eq!(engine_folders().len(), 4);
    assert!(terminal_env().iter().any(|(name, _)| name == "PATH"));
}

#[test]
fn desktop_keyboard_requires_a_fresh_scoped_herdr_open() {
    let id = "tui-d347b9da-651a-40d8-9adf-58ff119413dd";
    let fresh = Some(false);
    let scope = Some("scope");
    let hint = Some(protocol::TUI_KEYBOARD_V1);
    for scratch in [true, false] {
        assert!(access::check_open(id, scratch, fresh, fresh, scope, hint).is_ok());
        assert!(access::check_open(id, scratch, fresh, fresh, scope, None).is_ok());
        assert!(access::check_open(id, scratch, fresh, fresh, None, hint).is_err());
        assert!(access::check_open(id, scratch, Some(true), fresh, scope, hint).is_err());
        assert!(access::check_open(id, scratch, fresh, Some(true), scope, hint).is_err());
        assert!(
            access::check_open(id, scratch, fresh, fresh, scope, Some("kitty-v1\x1b[c")).is_err()
        );
    }
    let shell = "mode-terminal-scratch-d347b9da-651a-40d8-9adf-58ff119413dd";
    assert!(access::check_open(shell, true, fresh, fresh, scope, hint).is_err());
}

#[tokio::test]
async fn tui_only_attaches_in_its_original_scope_with_a_current_exact_project_grant() {
    let _serial = crate::browser::app_windows::TEST_WINDOWS.lock().await;
    use crate::agents::run_control::windows::note_window;
    use crate::browser::app_windows::{forget_current, set_current, WindowState};
    let fixture = Fixture::new();
    let window = "window-39";
    let scope = json!([ACCOUNT, "profile", "tui-window", "alpha"]).to_string();
    let id = "tui-d347b9da-651a-40d8-9adf-58ff119413dd";
    note_window(window, ACCOUNT);
    set_current(
        window,
        WindowState {
            profile: "profile".into(),
            window_id: "tui-window".into(),
            space: Some("alpha".into()),
        },
    );
    let open = |id: &str,
                folder: &Path,
                attach: Option<bool>,
                replay: Option<bool>,
                scope: Option<String>| {
        project_terminal_open(
            fixture.app.handle().clone(),
            fixture.webview(window),
            ACCOUNT.into(),
            id.into(),
            folder.to_string_lossy().into_owned(),
            100,
            24,
            replay,
            attach,
            scope,
            None,
            None,
        )
    };
    let missing = open(
        id,
        &fixture.folder,
        Some(true),
        Some(true),
        Some(scope.clone()),
    )
    .await;
    assert_eq!(missing.unwrap_err(), GONE);
    let plain = "mode-terminal-scratch-d347b9da-651a-40d8-9adf-58ff119413dd";
    let empty = Path::new("");
    for client in [plain, id] {
        assert_eq!(
            open(client, empty, Some(true), Some(true), Some(scope.clone()))
                .await
                .unwrap_err(),
            GONE
        );
        assert!(open(client, empty, None, None, Some(scope.clone()))
            .await
            .unwrap_err()
            .contains("explicitly"));
        assert_eq!(
            open(client, empty, Some(false), Some(false), None)
                .await
                .unwrap_err(),
            ELSEWHERE
        );
    }
    assert!(open(
        plain,
        &fixture.folder,
        Some(false),
        Some(false),
        Some(scope.clone())
    )
    .await
    .unwrap_err()
    .contains("explicitly"));
    assert_eq!(
        open(
            "mode-terminal-other",
            empty,
            Some(false),
            Some(false),
            Some(scope.clone())
        )
        .await
        .unwrap_err(),
        ELSEWHERE
    );
    let agent = "mode-terminal-agent-d347b9da-651a-40d8-9adf-58ff119413dd";
    let checkout = fixture.folder.join("linked worktree");
    std::fs::create_dir(&checkout).unwrap();
    // Neither a plain terminal launch nor a renderer restore can create an agent PTY.
    assert!(open(
        agent,
        &checkout,
        Some(false),
        Some(false),
        Some(scope.clone())
    )
    .await
    .unwrap_err()
    .contains("explicitly"));
    assert_eq!(
        open(
            agent,
            &checkout,
            Some(true),
            Some(true),
            Some(scope.clone())
        )
        .await
        .unwrap_err(),
        GONE
    );
    let start = |label: &str, terminal: &str, root: &Path| {
        workspace_agent::project_terminal_agent_open(
            fixture.webview(label),
            ACCOUNT.into(),
            terminal.into(),
            root.to_string_lossy().into_owned(),
            scope.clone(),
            protocol::TerminalAgent::Codex,
        )
    };
    assert!(start("settings", agent, &checkout).await.is_err());
    for other in [plain, id, "mode-terminal-another", "bridge-a"] {
        assert!(start(window, other, &checkout).await.is_err());
    }
    assert!(start(window, agent, empty).await.is_err());
    assert!(start(window, agent, fixture._data.path()).await.is_err());
    assert!(serde_json::from_str::<protocol::TerminalAgent>(r#""codex --args""#).is_err());
    assert!(serde_json::from_str::<protocol::TerminalAgent>(r#""/path/to/program""#).is_err());
    let original = ModeOwner::checked(window, &scope).await.unwrap();
    tracked().insert(
        plain.into(),
        Tracked {
            window: window.into(),
            account: ACCOUNT.into(),
            folder: PathBuf::new(),
            mode: Some(original),
            expected: 0,
            text: Utf8Stream::default(),
            catching_up: false,
            tui_detached: false,
        },
    );
    let scratch = project_terminal_list(fixture.webview(window), Some(scope.clone()))
        .await
        .unwrap();
    assert_eq!(scratch.len(), 1);
    assert_eq!(scratch[0].folder, "");
    assert!(check_tui_input(&fixture.webview(window), plain)
        .await
        .is_ok());
    note_window(window, "other");
    assert!(check_tui_input(&fixture.webview(window), plain)
        .await
        .is_err());
    note_window(window, ACCOUNT);
    tracked().remove(plain);
    assert_eq!(
        open(id, &fixture.folder, Some(false), Some(false), None)
            .await
            .unwrap_err(),
        ELSEWHERE
    );
    assert!(open(id, &fixture.folder, None, None, Some(scope.clone()))
        .await
        .unwrap_err()
        .contains("explicitly"));
    assert!(open(
        id,
        &fixture.folder,
        Some(false),
        Some(true),
        Some(scope.clone())
    )
    .await
    .unwrap_err()
    .contains("explicitly"));
    assert!(open(
        "tui-../elsewhere",
        &fixture.folder,
        Some(false),
        Some(false),
        Some(scope.clone())
    )
    .await
    .unwrap_err()
    .contains("explicitly"));
    let child = fixture.folder.join("child");
    std::fs::create_dir_all(&child).unwrap();
    assert_eq!(
        open(id, &child, Some(false), Some(false), Some(scope.clone()))
            .await
            .unwrap_err(),
        "That path isn't in a linked folder."
    );
    let owner = ModeOwner::checked(window, &scope).await.unwrap();
    tracked().insert(
        id.into(),
        Tracked {
            window: window.into(),
            account: ACCOUNT.into(),
            folder: fixture.folder.clone(),
            mode: Some(owner),
            expected: 0,
            text: Utf8Stream::default(),
            catching_up: false,
            tui_detached: false,
        },
    );
    let list = || project_terminal_list(fixture.webview(window), Some(scope.clone()));
    assert_eq!(list().await.unwrap()[0].id, id);
    assert_eq!(
        open(
            id,
            &fixture.folder,
            Some(false),
            Some(false),
            Some(scope.clone())
        )
        .await
        .unwrap_err(),
        ELSEWHERE
    );
    for (label, scope) in [
        ("window-32", scope.clone()),
        (
            window,
            json!([ACCOUNT, "profile", "tui-window", "beta"]).to_string(),
        ),
    ] {
        assert_eq!(
            project_terminal_detach(fixture.webview(label), scope, id.into())
                .await
                .unwrap_err(),
            ELSEWHERE
        );
    }
    assert!(!tracked().get(id).unwrap().tui_detached);
    assert!(check_tui_input(&fixture.webview(window), id).await.is_ok());
    tracked().get_mut(id).unwrap().tui_detached = true;
    assert_eq!(list().await.unwrap()[0].id, id);
    for blocked in [
        project_terminal_write(fixture.webview(window), id.into(), "x".into()).await,
        project_terminal_resize(fixture.webview(window), id.into(), 100, 30, None).await,
    ] {
        assert_eq!(blocked.unwrap_err(), "Reattach Herdr before sending input.");
    }
    tracked().get_mut(id).unwrap().tui_detached = false;
    assert!(project_terminal_detach(
        fixture.webview(window),
        scope.clone(),
        "mode-terminal-other".into()
    )
    .await
    .is_err());
    note_window(window, "other-account");
    assert!(check_tui_owner(&fixture.webview(window), id).await.is_err());
    note_window(window, ACCOUNT);
    let db = fixture.app.state::<MistyRuntime>().environment.store();
    crate::engines::store::remove_project(&db, ACCOUNT, fixture.folder.to_str().unwrap()).unwrap();
    assert!(list().await.unwrap().is_empty());
    assert!(
        project_terminal_write(fixture.webview(window), id.into(), "x".into())
            .await
            .is_err()
    );
    tracked().remove(id);
    forget_current(window);
    note_window(window, "");
}

#[tokio::test]
async fn global_mode_scope_matches_across_spaces_for_same_owner() {
    let _serial = crate::browser::app_windows::TEST_WINDOWS.lock().await;
    use crate::agents::run_control::windows::note_window;
    use crate::browser::app_windows::{forget_current, set_current, WindowState};

    let window = "window-31";
    let scope = serde_json::json!([ACCOUNT, "profile", "window-id", "global"]).to_string();
    let visit = |profile: &str, window_id: &str, space: Option<&str>| {
        set_current(
            window,
            WindowState {
                profile: profile.into(),
                window_id: window_id.into(),
                space: space.map(Into::into),
            },
        );
    };

    visit("profile", "window-id", Some("space-a"));
    note_window(window, ACCOUNT);
    let owner = ModeOwner::checked(window, &scope).await.unwrap();
    assert!(owner.matches(window));

    visit("profile", "window-id", Some("space-b"));
    assert!(owner.matches(window));

    visit("profile", "window-id", None);
    assert!(owner.matches(window));

    note_window(window, "other-account");
    assert!(!owner.matches(window));
    note_window(window, ACCOUNT);

    visit("other-profile", "window-id", Some("space-a"));
    assert!(!owner.matches(window));

    visit("profile", "other-window", Some("space-a"));
    assert!(!owner.matches(window));

    forget_current(window);
    note_window(window, "");
}

#[tokio::test]
async fn cold_restart_adoption_requires_matching_account_global_scope_and_folder_grant() {
    let _serial = crate::browser::app_windows::TEST_WINDOWS.lock().await;
    use crate::agents::run_control::windows::note_window;
    use crate::browser::app_windows::{forget_current, set_current, WindowState};

    let fixture = Fixture::new();
    let window = "window-32";
    let global_scope = serde_json::json!([ACCOUNT, "profile", "window-32", "global"]).to_string();
    let space_scope = serde_json::json!([ACCOUNT, "profile", "window-32", "space-b"]).to_string();
    set_current(
        window,
        WindowState {
            profile: "profile".into(),
            window_id: "window-32".into(),
            space: Some("space-b".into()),
        },
    );
    note_window(window, ACCOUNT);

    let mine_id = "mode-terminal-adopted-mine";
    let mk = |id: &str, account: Option<&str>, folder: PathBuf| protocol::TerminalInfo {
        id: id.into(),
        account: account.map(str::to_owned),
        window: "prev-window".into(),
        folder,
        seq: 11,
        created: false,
        running: true,
        title: Some("zsh".into()),
        resume_command: None,
        agent: None,
        state: protocol::AgentState::Idle,
        custom_label: None,
        cwd: None,
        session_id: None,
    };

    record_adoptable(
        ACCOUNT,
        &[
            mk(mine_id, Some(ACCOUNT), fixture.folder.clone()),
            mk("mode-terminal-no-acct", None, fixture.folder.clone()),
            mk(
                "mode-terminal-other",
                Some("other-acct"),
                fixture.folder.clone(),
            ),
        ],
    );
    assert_eq!(adopt::pool().len(), 1);
    assert!(adopt::pool().contains_key(mine_id));

    // A non-global Space scope must not adopt or leak global surviving terminals.
    let space_listed = project_terminal_list(fixture.webview(window), Some(space_scope))
        .await
        .unwrap();
    assert!(space_listed.is_empty());
    assert!(adopt::pool().contains_key(mine_id));

    // Mismatched folder cannot attach-only claim the adoptable terminal.
    let wrong_folder = fixture
        .folder
        .parent()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let wrong = project_terminal_open(
        fixture.app.handle().clone(),
        fixture.webview(window),
        ACCOUNT.into(),
        mine_id.into(),
        wrong_folder,
        80,
        24,
        Some(true),
        Some(true),
        Some(global_scope.clone()),
        None,
        None,
    )
    .await;
    assert!(wrong.is_err());

    // A global-scoped list for the same account adopts the surviving granted terminal.
    let global_listed = project_terminal_list(fixture.webview(window), Some(global_scope))
        .await
        .unwrap();
    assert_eq!(global_listed.len(), 1);
    assert_eq!(global_listed[0].id, mine_id);
    assert!(tracked().contains_key(mine_id));
    assert!(!adopt::pool().contains_key(mine_id));

    tracked().remove(mine_id);
    adopt::clear();
    forget_current(window);
    note_window(window, "");
}
