use super::*;

fn exited(code: i32) -> ProcessExit {
    ProcessExit {
        code: Some(code),
        signal: None,
    }
}

#[test]
fn a_run_is_remembered_after_a_reload() {
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();
    let run = journal.open("run-1", "acct").unwrap();
    let index = run.process_started("p.1.run-1", 0, true, "claude");
    run.note(RunNote::SessionId("sess-9".into()));
    run.process_exited(index, exited(0));
    assert_eq!(run.meta().state, RunState::Exited);

    let again = Journal::new(root.path().join("runs"));
    assert!(again.load().unwrap().interrupted.is_empty());
    let listed = again.list();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].session_id.as_deref(), Some("sess-9"));
    assert_eq!(listed[0].processes[0].exit, Some(exited(0)));
}

#[test]
fn a_run_that_is_over_keeps_no_file_open() {
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();
    let run = journal.open("run-1", "acct").unwrap();
    let open = |run: &RunJournal| lock(&run.outputs).is_some();
    let index = run.process_started("k", 0, false, "claude");
    run.append_output(1, "{}", false);
    assert!(open(&run));
    run.process_exited(index, exited(0));
    assert!(!open(&run));
    // What still comes is kept too, and nothing stays open for it.
    run.append_output(2, "{}", false);
    assert!(!open(&run));
    assert_eq!(run.outputs_since(0).len(), 2);
    // The next message of the same conversation starts a process again.
    run.process_started("k2", 0, false, "claude");
    run.append_output(3, "{}", false);
    assert!(open(&run));
    run.note(RunNote::Over);
    assert!(!open(&run));
}

#[cfg(unix)]
#[test]
fn files_are_private_to_their_user() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();
    let run = journal.open("run-p", "acct").unwrap();
    run.process_started("k", 0, false, "codex");
    run.append_output(1, "{}", false);
    let mode =
        |path: std::path::PathBuf| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(root.path().join("runs")), 0o700);
    assert_eq!(mode(root.path().join("runs/run-p")), 0o700);
    assert_eq!(mode(root.path().join("runs/run-p/outputs.ndjson")), 0o600);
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
    journal.open("run-empty", "acct").unwrap();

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
}

#[test]
fn old_runs_are_swept_but_live_ones_never() {
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();
    let live = journal.open("run-live", "acct").unwrap();
    live.process_started("k", 0, false, "claude");
    live.update(|meta| meta.started_at_ms = 0);
    let old = journal.open("run-old", "acct").unwrap();
    let index = old.process_started("k", 0, false, "claude");
    old.process_exited(index, exited(1));
    old.update(|meta| meta.exited_at_ms = Some(0));

    assert_eq!(journal.sweep(now_ms()), 1);
    assert!(journal.get("run-old").is_none());
    assert!(journal.get("run-live").is_some());
    assert!(!root.path().join("runs/run-old").exists());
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
fn a_message_for_an_open_session_counts_as_one_of_its_runs() {
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();
    let run = journal.open("engine-1", "acct").unwrap();
    run.process_started("k", 0, false, "claude");
    run.note(RunNote::Invocation("turn-2".into()));
    run.note(RunNote::Invocation("turn-2".into()));
    assert_eq!(journal.counts(), (1, 0));
    assert_eq!(run.meta().invocations, ["turn-2"]);
    assert!(journal.holding("turn-2").is_some());
}

#[test]
fn a_hosted_runs_items_are_kept_by_sequence() {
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
    let again = Journal::new(root.path().join("runs"));
    again.load().unwrap();
    assert_eq!(again.get("run-h").unwrap().outputs_since(2).len(), 1);
}

#[test]
fn a_run_a_crash_cut_off_keeps_its_request_and_asks_for_a_look() {
    let root = tempfile::tempdir().unwrap();
    let journal = Journal::new(root.path().join("runs"));
    journal.load().unwrap();
    let in_flight = journal.open("run-inflight", "acct").unwrap();
    in_flight.process_started("p.1.inflight", u32::MAX - 5, false, "claude");
    in_flight.set_request_id("req-123".into());
    assert!(!in_flight.meta().needs_review);

    let again = Journal::new(root.path().join("runs"));
    assert_eq!(again.load().unwrap().interrupted, ["run-inflight"]);
    let meta = again.get("run-inflight").unwrap().meta();
    assert_eq!(meta.state, RunState::Interrupted);
    assert!(meta.needs_review);
    assert_eq!(meta.request_id.as_deref(), Some("req-123"));
}
