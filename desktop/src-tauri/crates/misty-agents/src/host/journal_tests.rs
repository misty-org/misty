use super::*;

fn exited(code: i32) -> ProcessExit {
    ProcessExit {
        code: Some(code),
        signal: None,
    }
}

#[test]
fn output_is_kept_on_disk_by_offset_and_survives_a_reload() {
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();
    let run = journal.open("run-1", "acct").unwrap();
    let index = run.process_started("p.1.run-1", 0, true, "claude");
    run.write(index, Stream::Stdout, b"hello ");
    run.write(index, Stream::Stdout, b"world");
    run.write(index, Stream::Stderr, b"oops");
    assert_eq!(run.read(index, Stream::Stdout, 0).unwrap(), b"hello world");
    assert_eq!(run.read(index, Stream::Stdout, 6).unwrap(), b"world");
    assert_eq!(run.read(index, Stream::Stdout, 11).unwrap(), b"");
    assert_eq!(run.length(index, Stream::Stderr), 4);
    run.note(RunNote::SessionId("sess-9".into()));
    run.note(RunNote::Request("{\"prompt\":\"hi\"}".into()));
    run.process_exited(index, exited(0));
    assert_eq!(run.meta().state, RunState::Exited);

    let again = Journal::new(root.path().join("runs"));
    let loaded = again.load().unwrap();
    assert!(loaded.interrupted.is_empty());
    let run = again.get("run-1").unwrap();
    let meta = run.meta();
    assert_eq!(meta.session_id.as_deref(), Some("sess-9"));
    assert_eq!(run.read(0, Stream::Stdout, 3).unwrap(), b"lo world");
    let listed = again.list();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].exit, Some(exited(0)));
    assert_eq!(listed[0].request.as_deref(), Some("{\"prompt\":\"hi\"}"));
}

#[test]
fn a_run_that_is_over_keeps_no_file_open() {
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();
    let run = journal.open("run-1", "acct").unwrap();
    let open = |run: &RunJournal| {
        let segments = lock(&run.segments)
            .values()
            .filter(|kept| kept.file.is_some())
            .count();
        segments
            + usize::from(lock(&run.stdin).is_some())
            + usize::from(lock(&run.outputs).is_some())
    };
    let index = run.process_started("k", 0, false, "claude");
    run.note_stdin(b"hi");
    run.write(index, Stream::Stdout, b"x");
    run.append_output(1, "{}", false);
    assert_eq!(open(&run), 3);
    run.process_exited(index, exited(0));
    assert_eq!(open(&run), 0);
    // What still comes is kept too, and nothing stays open for it.
    run.append_output(2, "{}", false);
    run.note_stdin(b"late");
    assert_eq!(open(&run), 0);
    assert_eq!(run.outputs_since(0).len(), 2);
    // The next message of the same conversation starts a process again.
    run.process_started("k2", 0, false, "claude");
    run.append_output(3, "{}", false);
    assert_eq!(open(&run), 1);
    run.note(RunNote::State(RunState::Exited));
    assert_eq!(open(&run), 0);
}

#[cfg(unix)]
#[test]
fn files_are_private_to_their_user() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();
    let run = journal.open("run-p", "acct").unwrap();
    let index = run.process_started("k", 0, false, "codex");
    run.write(index, Stream::Stdout, b"x");
    run.note_stdin(b"secret prompt");
    let mode =
        |path: std::path::PathBuf| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(root.path().join("runs")), 0o700);
    assert_eq!(mode(root.path().join("runs/run-p")), 0o700);
    assert_eq!(mode(root.path().join("runs/run-p/p0.stdout.log")), 0o600);
    assert_eq!(mode(root.path().join("runs/run-p/stdin.log")), 0o600);
}

#[test]
fn a_stream_past_its_cap_keeps_a_rolling_tail_and_says_what_it_lost() {
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::with_cap(root.path().join("runs"), 20);
    journal.load().unwrap();
    let run = journal.open("run-cap", "acct").unwrap();
    let index = run.process_started("k", 0, false, "claude");
    for chunk in [b"aaaaaaaa", b"bbbbbbbb", b"cccccccc", b"dddddddd"] {
        run.write(index, Stream::Stdout, chunk);
    }
    assert_eq!(run.length(index, Stream::Stdout), 32);
    assert_eq!(run.read(index, Stream::Stdout, 0), None);
    let kept = run.meta().processes[0].streams[0].clone();
    assert_eq!(kept.truncated_before, 16);
    assert_eq!(kept.base, 24);
    assert_eq!(
        run.read(index, Stream::Stdout, 16).unwrap(),
        b"ccccccccdddddddd"
    );
    assert_eq!(
        run.read(index, Stream::Stdout, 20).unwrap(),
        b"ccccdddddddd"
    );
    assert_eq!(run.read(index, Stream::Stdout, 28).unwrap(), b"dddd");
}

#[test]
fn a_run_whose_process_is_gone_after_a_restart_is_interrupted() {
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();
    let gone = journal.open("run-gone", "acct").unwrap();
    gone.process_started("k1", u32::MAX - 7, true, "claude");
    gone.note(RunNote::SessionId("s".into()));
    let reused = journal.open("run-reused", "acct").unwrap();
    let index = reused.process_started("k2", std::process::id(), false, "codex");
    reused.update(|meta| {
        meta.processes[index as usize].start_token = Some(1);
    });
    let done = journal.open("run-done", "acct").unwrap();
    let index = done.process_started("k3", u32::MAX - 9, false, "claude");
    done.process_exited(index, exited(0));
    let empty = journal.open("run-empty", "acct").unwrap();
    empty.note(RunNote::Engine("claude".into()));

    let again = Journal::new(root.path().join("runs"));
    let mut interrupted = again.load().unwrap().interrupted;
    interrupted.sort();
    assert_eq!(interrupted, ["run-empty", "run-gone", "run-reused"]);
    assert_eq!(
        again.get("run-gone").unwrap().meta().state,
        RunState::Interrupted
    );
    assert!(again.get("run-gone").unwrap().meta().processes[0].lost);
    assert_eq!(
        again.get("run-done").unwrap().meta().state,
        RunState::Exited
    );
    assert_eq!(again.counts(), (0, 0));
}

#[test]
fn notes_move_the_runs_state_and_count_what_is_going() {
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();
    let run = journal.open("run-n", "acct").unwrap();
    run.process_started("k", 0, false, "claude");
    assert_eq!(journal.counts(), (1, 0));
    run.note(RunNote::Waiting(true));
    assert_eq!(run.meta().state, RunState::Waiting);
    assert_eq!(journal.counts(), (0, 1));
    run.note(RunNote::Waiting(false));
    assert_eq!(journal.counts(), (1, 0));
    run.note(RunNote::State(RunState::Resumed));
    assert!(run.meta().resumed);
}

#[test]
fn forgotten_and_old_runs_are_swept_but_live_ones_never() {
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();
    let forgotten = journal.open("run-f", "acct").unwrap();
    let index = forgotten.process_started("k", 0, false, "claude");
    forgotten.process_exited(index, exited(0));
    journal.forget("run-f");
    assert!(journal.list().iter().all(|run| run.run_id != "run-f"));
    assert!(journal.get("run-f").is_some());
    let live = journal.open("run-live", "acct").unwrap();
    live.process_started("k", 0, false, "claude");
    live.update(|meta| meta.started_at_ms = 0);
    let old = journal.open("run-old", "acct").unwrap();
    let index = old.process_started("k", 0, false, "claude");
    old.process_exited(index, exited(1));
    old.update(|meta| meta.exited_at_ms = Some(0));

    let later = now_ms() + KEEP_AFTER_FORGET_MS + 1;
    assert_eq!(journal.sweep(later), 2);
    assert!(journal.get("run-f").is_none());
    assert!(journal.get("run-old").is_none());
    assert!(journal.get("run-live").is_some());
    assert!(!root.path().join("runs/run-f").exists());
    assert!(root.path().join("runs/run-live").exists());
}

#[test]
fn run_ids_that_could_leave_the_folder_get_no_journal() {
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();
    for bad in ["", "..", "../x", "a/b", ".hidden", "a b"] {
        assert!(journal.open(bad, "acct").is_none(), "{bad}");
    }
    assert!(journal.open("chat:run_1-2.3", "acct").is_some());
}

#[test]
fn a_reused_process_counts_again_for_each_turn_it_takes() {
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();
    let run = journal.open("engine-1", "acct").unwrap();
    run.process_started("k", 0, false, "claude");
    journal.forget("engine-1");
    assert_eq!(journal.counts(), (0, 0));
    run.note(RunNote::Invocation("turn-2".into()));
    run.note(RunNote::Invocation("turn-2".into()));
    assert_eq!(journal.counts(), (1, 0));
    assert_eq!(run.meta().invocations, ["turn-2"]);
    run.note(RunNote::Handled);
    assert!(run.meta().resumed);
    assert_eq!(run.meta().state, RunState::Running);
}

#[test]
fn a_hosted_runs_items_are_kept_by_sequence_and_its_tool_tokens_while_it_lives() {
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();
    let run = journal.open("run-h", "acct").unwrap();
    run.process_started("host.1.run-h", 0, true, "claude");
    run.append_output(1, "{\"type\":\"turn_updated\"}", false);
    run.append_output(2, "{\"type\":\"item_delta\"}", true);
    run.append_output(3, "{\"type\":\"terminal\"}", false);
    assert_eq!(
        run.outputs_since(1),
        vec![
            (2, "{\"type\":\"item_delta\"}".to_owned()),
            (3, "{\"type\":\"terminal\"}".to_owned()),
        ]
    );
    assert_eq!(run.outputs_since(0).len(), 3);
    assert!(run.outputs_since(3).is_empty());
    run.note(RunNote::McpToken("token-of-run-h-0001".into()));
    run.note(RunNote::McpToken("token-of-run-h-0001".into()));
    assert_eq!(
        journal.mcp_tokens(),
        vec![("token-of-run-h-0001".to_owned(), "run-h".to_owned())]
    );
    run.process_exited(0, exited(0));
    assert!(journal.mcp_tokens().is_empty());
    let again = Journal::new(root.path().join("runs"));
    again.load().unwrap();
    assert_eq!(again.get("run-h").unwrap().outputs_since(2).len(), 1);
}

#[test]
fn load_keeping_marks_uncarried_interrupted_runs_as_needs_review_and_loads_legacy_meta() {
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();

    let in_flight = journal.open("run-inflight", "acct").unwrap();
    in_flight.process_started("p.1.inflight", u32::MAX - 5, false, "claude");
    in_flight.set_request_id("req-123".into());
    assert!(!in_flight.meta().needs_review);
    assert_eq!(in_flight.meta().request_id.as_deref(), Some("req-123"));

    let carried = journal.open("run-carried", "acct").unwrap();
    carried.process_started("p.1.carried", u32::MAX - 6, false, "claude");

    // Simulate a legacy meta.json written before `request_id` and `needs_review` existed.
    let legacy_dir = root.path().join("runs").join("run-legacy");
    std::fs::create_dir_all(&legacy_dir).unwrap();
    let legacy_meta = serde_json::json!({
        "run_id": "run-legacy",
        "account": "acct",
        "thread": null,
        "engine": "claude",
        "agent": null,
        "title": null,
        "session_id": "s-legacy",
        "request": null,
        "state": "Exited",
        "waiting": false,
        "resumed": false,
        "started_at_ms": now_ms(),
        "exited_at_ms": now_ms(),
        "forgotten_at_ms": null,
        "processes": []
    });
    std::fs::write(
        legacy_dir.join("meta.json"),
        serde_json::to_vec(&legacy_meta).unwrap(),
    )
    .unwrap();

    let again = Journal::new(root.path().join("runs"));
    let mut kept = std::collections::HashSet::new();
    kept.insert("p.1.carried".to_owned());
    let loaded = again.load_keeping(&kept).unwrap();
    assert_eq!(loaded.interrupted, vec!["run-inflight".to_owned()]);

    let interrupted_meta = again.get("run-inflight").unwrap().meta();
    assert_eq!(interrupted_meta.state, RunState::Interrupted);
    assert!(interrupted_meta.needs_review);
    assert_eq!(interrupted_meta.request_id.as_deref(), Some("req-123"));
    assert!(interrupted_meta.info().needs_review);

    let carried_meta = again.get("run-carried").unwrap().meta();
    assert_eq!(carried_meta.state, RunState::Running);
    assert!(!carried_meta.needs_review);

    let legacy_loaded = again.get("run-legacy").unwrap().meta();
    assert_eq!(legacy_loaded.state, RunState::Exited);
    assert!(!legacy_loaded.needs_review);
    assert_eq!(legacy_loaded.request_id, None);
}
