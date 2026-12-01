use super::*;
use serde_json::json;
use std::sync::atomic::Ordering;

fn entry(run_id: &str, pid: u32) -> ChildEntry {
    ChildEntry {
        child: None,
        pid,
        run_id: run_id.to_string(),
        killed: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        reader_abort: Arc::new(std::sync::OnceLock::new()),
        stdin: None,
        questions: Arc::new(Mutex::new(HashMap::new())),
        plans: Arc::new(Mutex::new(HashMap::new())),
    }
}

fn prefs(model: &str) -> FollowupPrefs {
    FollowupPrefs {
        model: Some(model.to_string()),
        effort: None,
        permission: None,
        provider_id: None,
        allowed_tools: None,
        launch: Vec::new(),
        dirs: Vec::new(),
        warm: true,
    }
}

#[tokio::test]
async fn a_pending_rpc_reply_is_answered_once_and_settled_with_its_run() {
    let registry = ProcessRegistry::default();
    let first = registry.register_pending_rpc_reply("run-1", "7").unwrap();
    assert!(registry.register_pending_rpc_reply("run-1", "7").is_err());
    assert!(registry.resolve_pending_rpc_reply("run-1", "7", Ok(json!({"ok": true}))));
    assert_eq!(first.await.unwrap().unwrap(), json!({"ok": true}));
    assert!(!registry.resolve_pending_rpc_reply("run-1", "7", Ok(json!(null))));

    let dropped = registry.register_pending_rpc_reply("run-1", "8").unwrap();
    registry.remove_pending_rpc_reply("run-1", "8");
    assert!(dropped.await.is_err());

    let mine = registry.register_pending_rpc_reply("run-2", "1").unwrap();
    let also_mine = registry.register_pending_rpc_reply("run-2", "2").unwrap();
    let other = registry.register_pending_rpc_reply("run-3", "1").unwrap();
    registry.settle_pending_rpc_replies("run-2");
    assert!(mine.await.unwrap().is_err());
    assert!(also_mine.await.unwrap().is_err());
    assert!(registry.resolve_pending_rpc_reply("run-3", "1", Err("no".into())));
    assert_eq!(other.await.unwrap().unwrap_err(), "no");
}

#[tokio::test]
async fn lines_reach_every_key_of_a_run_until_its_stdin_closes() {
    let registry = ProcessRegistry::default();
    registry.insert("run-1".into(), entry("run-1", 501));
    registry.insert_alias("session-1".into(), entry("run-1", 501));
    registry.insert("run-2".into(), entry("run-2", 502));
    assert_eq!(
        registry
            .write_line("session-1", "hi".into())
            .await
            .unwrap_err(),
        "the session is no longer accepting input"
    );

    let mut child = tokio::process::Command::new("cat")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let stdin = Arc::new(TokioMutex::new(child.stdin.take()));
    registry.set_stdin("run-1", Arc::clone(&stdin));
    registry.set_stdin("missing", Arc::new(TokioMutex::new(None)));
    assert!(registry.get("run-2").unwrap().stdin.is_none());

    registry.write_line("run-1", "first".into()).await.unwrap();
    registry
        .write_line("session-1", "{\"second\":2}".into())
        .await
        .unwrap();
    registry.close_stdin("session-1");
    registry.close_stdin("missing");
    let output = tokio::time::timeout(std::time::Duration::from_secs(10), child.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "first\n{\"second\":2}\n"
    );
    assert_eq!(
        registry
            .write_line("run-1", "late".into())
            .await
            .unwrap_err(),
        "the session's stdin is already closed"
    );
}

#[test]
fn questions_and_plans_drain_once_with_their_revisions() {
    let registry = ProcessRegistry::default();
    let run = entry("run-1", 11);
    run.questions
        .lock()
        .unwrap()
        .insert("q-1".into(), json!({"question": "Which?"}));
    run.plans
        .lock()
        .unwrap()
        .insert("p-1".into(), json!({"revision": 3, "plan": "do it"}));
    run.plans
        .lock()
        .unwrap()
        .insert("p-2".into(), json!({"plan": "no revision"}));
    registry.insert("run-1".into(), run);

    assert_eq!(registry.take_questions("run-1"), ["q-1"]);
    assert!(registry.take_questions("run-1").is_empty());
    assert!(registry.take_questions("nobody").is_empty());

    let mut plans = registry.take_plans("run-1");
    plans.sort_by(|a, b| a.0.cmp(&b.0));
    let revisions: Vec<(&str, i64)> = plans
        .iter()
        .map(|(id, revision, _)| (id.as_str(), *revision))
        .collect();
    assert_eq!(revisions, [("p-1", 3), ("p-2", 0)]);
    assert_eq!(plans[0].2["plan"], "do it");
    assert!(registry.take_plans("run-1").is_empty());
    assert!(registry.take_plans("nobody").is_empty());
}

#[test]
fn warm_followups_keep_the_newest_and_expire_only_their_own_idle_spell() {
    let registry = ProcessRegistry::default();
    registry.set_awaiting_followup("cold", "run-cold", prefs("m"));
    let mut spells = Vec::new();
    for n in 0..WARM_MAX {
        let (since, evicted) =
            registry.set_warm_followup(&format!("s-{n}"), &format!("run-{n}"), prefs("m"));
        assert!(evicted.is_empty());
        spells.push(since);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let (newest, evicted) = registry.set_warm_followup("s-new", "run-new", prefs("m"));
    assert_eq!(evicted, ["run-0"]);
    assert!(registry.take_awaiting_followup("s-0").is_none());
    assert_eq!(
        registry.take_awaiting_followup("cold").unwrap().run_id,
        "run-cold"
    );

    assert!(!registry.expire_warm_followup("s-1", "run-other", spells[1]));
    assert!(!registry.expire_warm_followup("s-1", "run-1", newest));
    assert!(registry.expire_warm_followup("s-1", "run-1", spells[1]));
    assert!(!registry.expire_warm_followup("s-1", "run-1", spells[1]));

    let taken = registry.take_awaiting_followup("s-2").unwrap();
    assert_eq!(taken.idle_since, Some(spells[2]));
    registry.restore_awaiting_followup("s-2", taken);
    let again = registry.take_awaiting_followup("s-2").unwrap();
    assert_eq!(again.run_id, "run-2");
    assert_eq!(again.prefs, prefs("m"));
}

#[tokio::test(start_paused = true)]
async fn an_idle_warm_session_is_reaped_after_the_idle_window() {
    let registry = Arc::new(ProcessRegistry::default());
    let (since, _) = registry.set_warm_followup("s-1", "run-1", prefs("m"));
    reap_when_idle(Arc::clone(&registry), "s-1".into(), "run-1".into(), since);
    let (touched, _) = registry.set_warm_followup("s-2", "run-2", prefs("m"));
    reap_when_idle(
        Arc::clone(&registry),
        "s-2".into(),
        "run-2".into(),
        touched - std::time::Duration::from_millis(1),
    );
    tokio::time::sleep(WARM_IDLE + std::time::Duration::from_secs(1)).await;
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    assert!(registry.take_awaiting_followup("s-1").is_none());
    assert_eq!(
        registry.take_awaiting_followup("s-2").unwrap().run_id,
        "run-2"
    );
}

#[test]
fn keys_move_only_where_nothing_else_lives() {
    let registry = ProcessRegistry::default();
    registry.insert("run-1".into(), entry("run-1", 21));
    registry.insert("run-2".into(), entry("run-2", 22));
    registry.rekey("run-1", "run-2".into());
    assert_eq!(registry.get("run-2").unwrap().pid, 22);
    registry.rekey("run-1", "run-1".into());
    registry.rekey("ghost", "s-ghost".into());
    assert!(registry.get("s-ghost").is_none());
    registry.rekey("run-1", "s-1".into());
    assert_eq!(registry.get("s-1").unwrap().run_id, "run-1");

    registry.insert_alias("s-1".into(), entry("run-2", 22));
    assert_eq!(registry.get("s-1").unwrap().run_id, "run-1");

    registry.remove_if_pid("s-1", 99);
    assert!(registry.get("s-1").is_some());
    registry.remove_if_pid("s-1", 21);
    assert!(registry.get("s-1").is_none());
    assert!(registry.get("run-1").is_some());

    registry.remove_reservation("run-2");
    assert!(registry.get("run-2").is_some());
}

#[tokio::test]
async fn kill_all_stops_every_child_and_its_reader() {
    let registry = ProcessRegistry::default();
    let child = tokio::process::Command::new("sleep")
        .arg("30")
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let pid = child.id().unwrap();
    let child = Arc::new(TokioMutex::new(child));
    let reader = tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
    });
    let mut run = entry("run-1", pid);
    run.child = Some(Arc::clone(&child));
    let _ = run.reader_abort.set(reader.abort_handle());
    registry.insert("run-1".into(), run.clone());
    registry.insert_alias("s-1".into(), run);
    registry.insert("reserved".into(), entry("reserved", 0));

    registry.kill_all();
    assert!(registry.get("run-1").is_none());
    assert!(registry.get("reserved").is_none());
    assert!(reader.await.unwrap_err().is_cancelled());
    let status = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        child.lock().await.wait().await
    })
    .await
    .unwrap()
    .unwrap();
    assert!(!status.success());
}

#[tokio::test]
async fn killing_a_reservation_marks_it_and_unknown_keys_kill_nothing() {
    let registry = Arc::new(ProcessRegistry::default());
    assert!(!registry.kill("nobody"));
    let reserved = entry("run-1", 0);
    let killed = Arc::clone(&reserved.killed);
    registry.insert("run-1".into(), reserved);
    assert!(registry.kill("run-1"));
    assert!(killed.load(Ordering::SeqCst));
}

#[test]
fn virtual_pids_never_repeat() {
    let first = next_virtual_pid();
    let second = next_virtual_pid();
    assert!(second > first);
    assert!(first >= u32::MAX / 2);
}
