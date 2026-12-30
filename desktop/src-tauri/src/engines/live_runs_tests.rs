use super::*;

#[test]
fn only_engines_with_an_adapter_have_a_kind() {
    assert_eq!(kind_of("claude"), Some(EngineKind::Claude));
    assert_eq!(kind_of("codex"), Some(EngineKind::Codex));
    assert_eq!(kind_of("gemini"), Some(EngineKind::Acp(AcpFlavor::Gemini)));
    assert_eq!(kind_of("acp"), None);
    assert_eq!(kind_of("something-else"), None);
}

#[test]
fn misty_launch_modes_map_onto_the_four_modes() {
    assert_eq!(mode_of("manual"), MistyMode::Supervised);
    assert_eq!(mode_of("auto"), MistyMode::AcceptEdits);
    assert_eq!(mode_of("plan"), MistyMode::Plan);
    assert_eq!(mode_of("bypass"), MistyMode::FullAccess);
    assert_eq!(mode_of("anything"), MistyMode::Supervised);
}

#[test]
fn a_run_no_session_holds_is_not_owned() {
    assert!(live_of("no-such-run").is_none());
    assert!(!stop("no-such-run"));
}

const KINDS: [EngineKind; 7] = [
    EngineKind::Claude,
    EngineKind::Codex,
    EngineKind::GEMINI,
    EngineKind::GROK,
    EngineKind::AGY,
    EngineKind::OPENCODE,
    EngineKind::HERMES,
];

fn servers(token: &str) -> Value {
    json!({ "misty": {
        "type": "http",
        "url": "http://127.0.0.1:47601/mcp",
        "headers": { "Authorization": format!("Bearer {token}") },
    } })
}

fn launch_with(kind: EngineKind, mcp_servers: Option<Value>) -> Launch {
    Launch {
        kind,
        run_id: "run-2".into(),
        account: "ana".into(),
        conversation: "chat-1".into(),
        folder: "/tmp".into(),
        notes: None,
        session: Some("native-1".into()),
        resume_override: None,
        rollback_before_turn: None,
        prompt: "And now?".into(),
        images: Vec::new(),
        model: None,
        effort: None,
        profile_id: None,
        permission: "manual".into(),
        sandboxed: false,
        mcp_servers,
        system: Some("Be short.".into()),
        key: Vec::new(),
        runner: super::super::core_runner::RunnerOptions::of("run-2", &Value::Null),
    }
}

/// What each engine is started with, as `prepare` makes it.
fn prepared_for(launch: &Launch) -> Prepared {
    let req = super::super::SendRequest {
        session_id: launch.session.clone(),
        permission: Some(launch.permission.clone()),
        mcp_servers: launch.mcp_servers.clone(),
        system: launch.system.clone(),
        ..super::super::SendRequest::for_test(&launch.folder, &launch.prompt)
    };
    let engine = super::super::engine_by_id(launch.kind.id()).unwrap();
    let mut prepared = Prepared {
        req,
        bin: "/tools/agent".into(),
        args: Vec::new(),
        env: Vec::new(),
        extra_dirs: Vec::new(),
        attachments: Vec::new(),
        config: Value::Null,
        identity: Value::Null,
        cleanup: Vec::new(),
    };
    match launch.kind {
        EngineKind::Claude => claude_core::prepare(&mut prepared, launch).unwrap(),
        EngineKind::Codex => {
            let built = engine.host_command(&prepared.req, "fake-bin").unwrap();
            codex_core::prepare(&mut prepared, launch, built.command.as_std());
        }
        EngineKind::Acp(_) => {
            let built = engine.host_command(&prepared.req, "fake-bin").unwrap();
            prepared.args = built
                .command
                .as_std()
                .get_args()
                .map(OsString::from)
                .collect();
        }
    }
    prepared
}

fn running(launch: &Launch, prepared: &Prepared) -> Live {
    let slot = Arc::new(OnceLock::new());
    let info = misty_core::protocol::EngineInfo {
        session: format!("live-test-{}\nrun-1", launch.kind.id()),
        run_id: "run-1".into(),
        account: launch.account.clone(),
        engine: launch.kind.id().into(),
        folder: None,
        open_turn: None,
        native_session: None,
        seq: 0,
        turn_from: 0,
        request: None,
        waiting: Vec::new(),
    };
    Live {
        key: "live-test".into(),
        kind: launch.kind,
        engine_run: "run-1".into(),
        account: launch.account.clone(),
        conversation: launch.conversation.clone(),
        folder: launch.folder.clone(),
        roots: Vec::new(),
        fingerprint: fingerprint(launch, prepared),
        once: false,
        hosted: super::super::hosted::adopt(&info, hooks(&slot, launch.kind, "/tmp".into())),
        inner: Mutex::new(Inner {
            chat_run: None,
            projector: Projector::default(),
            seq: 0,
            session_id: None,
            cleanup: Vec::new(),
            idle: 0,
            closing: false,
            waiting: 0,
            plans: HashMap::new(),
        }),
    }
}

fn clean(prepared: Prepared) {
    super::super::cleanup_staged_files(&prepared.cleanup);
}

#[test]
fn a_second_message_with_the_same_tools_goes_to_the_running_process() {
    let _home = support::paths::HOME_ENV_LOCK.lock();
    for kind in KINDS {
        let first = launch_with(kind, Some(servers("token-one")));
        let started = prepared_for(&first);
        let live = running(&first, &started);
        let second = launch_with(kind, Some(servers("token-one")));
        let again = prepared_for(&second);
        assert!(
            live.can_take(&second, &fingerprint(&second, &again)),
            "{kind:?}"
        );
        clean(started);
        clean(again);
    }
}

#[test]
fn other_tools_replace_the_process_and_the_new_one_goes_on_with_the_conversation() {
    let _home = support::paths::HOME_ENV_LOCK.lock();
    let mut moved = servers("token-one");
    moved["misty"]["url"] = json!("http://127.0.0.1:47602/mcp");
    let mut more = servers("token-one");
    more["docs"] = json!({ "command": "docs-server" });
    for kind in KINDS {
        let first = launch_with(kind, Some(servers("token-one")));
        let started = prepared_for(&first);
        let live = running(&first, &started);
        clean(started);
        assert!(!live.fingerprint.contains("token-one"), "{kind:?}");
        for changed in [
            None,
            Some(servers("token-two")),
            Some(moved.clone()),
            Some(more.clone()),
        ] {
            let next = launch_with(kind, changed);
            let prepared = prepared_for(&next);
            assert!(
                !live.can_take(&next, &fingerprint(&next, &prepared)),
                "{kind:?}"
            );
            let resumed = hosted_spec(&next, &prepared).resume.unwrap();
            assert_eq!(resumed.session_id, "native-1", "{kind:?}");
            assert!(!resumed.fork);
            clean(prepared);
        }
    }
}

#[test]
fn no_engine_gets_the_token_for_misty_s_tools_as_an_argument() {
    let _home = support::paths::HOME_ENV_LOCK.lock();
    for kind in KINDS {
        let launch = launch_with(kind, Some(servers("token-one")));
        let prepared = prepared_for(&launch);
        let spec = hosted_spec(&launch, &prepared);
        assert!(
            spec.args.iter().all(|arg| !arg.contains("token-one")),
            "{kind:?}: {:?}",
            spec.args
        );
        // It goes over another way: in the environment for Codex, and through `mcp` for the rest.
        let elsewhere = match kind {
            EngineKind::Codex => super::super::engine_by_id("codex")
                .unwrap()
                .host_command(&prepared.req, "fake-bin")
                .unwrap()
                .command
                .as_std()
                .get_envs()
                .any(|(_, value)| value.is_some_and(|value| value == "token-one")),
            _ => spec.mcp.to_string().contains("token-one"),
        };
        assert!(elsewhere, "{kind:?}");
        clean(prepared);
    }
}
