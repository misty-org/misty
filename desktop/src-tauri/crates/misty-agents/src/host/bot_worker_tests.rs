use super::*;

fn every_minute(worker: &BotWorker) -> DurableBotSchedule {
    worker
        .upsert_schedule(UpsertScheduleArgs {
            id: Some("sched_1".into()),
            bot_id: "bot_1".into(),
            name: "Minute check".into(),
            prompt: "Check the build".into(),
            cron: "* * * * *".into(),
            timezone: "UTC".into(),
            retry_limit: 1,
            missed_run_policy: "run_once".into(),
            enabled: true,
            setup: Some(BotRunSetup {
                session_id: "sess_1".into(),
                provider: "claude".into(),
                model: None,
                location: None,
                instructions: None,
            }),
        })
        .unwrap()
}

#[test]
fn a_due_run_starts_once_across_restarts_and_never_while_paused() {
    let dir = tempfile::tempdir().unwrap();
    let made = every_minute(&BotWorker::new(dir.path())).checked_until_ms;

    let worker = BotWorker::new(dir.path());
    assert!(worker.take_due_runs(made).is_empty());
    let due = worker.take_due_runs(made + 5 * 60_000);
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].run.prompt, "Check the build");
    assert_eq!(due[0].setup.session_id, "sess_1");

    let restarted = BotWorker::new(dir.path());
    assert!(restarted.take_due_runs(made + 5 * 60_000).is_empty());
    let state = restarted.snapshot(Some("bot_1"));
    assert_eq!(state["scheduled_runs"][0]["outcome"], "failed");
    assert_eq!(state["schedules"][0]["last_outcome"], "failed");

    restarted.set_schedule_enabled("sched_1", false).unwrap();
    assert!(restarted.take_due_runs(made + 9 * 60_000).is_empty());
}

#[test]
fn how_a_run_ended_is_kept_for_the_bots_thread() {
    let dir = tempfile::tempdir().unwrap();
    let worker = BotWorker::new(dir.path());
    every_minute(&worker);
    let due = worker.take_run_now("sched_1").unwrap();
    worker.finish_scheduled_run(
        &due.run.occurrence_id,
        "completed",
        "All green.".into(),
        None,
    );
    let state = BotWorker::new(dir.path()).snapshot(Some("bot_1"));
    assert_eq!(state["scheduled_runs"][0]["reply"], "All green.");
    assert_eq!(state["scheduled_runs"][0]["run_id"], due.run.run_id);
    assert_eq!(state["schedules"][0]["last_outcome"], "completed");
    assert!(worker.snapshot(Some("other"))["scheduled_runs"]
        .as_array()
        .unwrap()
        .is_empty());
    assert!(worker.take_run_now("missing").is_err());
}

#[test]
fn durable_worker_persists_two_child_delegations_reconciles_restart_and_enforces_single_approval() {
    let dir = tempfile::tempdir().unwrap();
    {
        let worker = BotWorker::new(dir.path());
        let (del_a, replay_a) = worker
            .dispatch_delegation(DispatchDelegationArgs {
                delegation_id: Some("del_orbit_a".into()),
                bot_id: "bot_harbor".into(),
                parent_request_id: "parent_1".into(),
                child_request_id: "child_req_a".into(),
                run_id: Some("run_a".into()),
                target_device_id: "dev_a".into(),
                target_device_name: Some("Desktop A".into()),
                target_workspace_id: "ws_orbit_a".into(),
                target_workspace_name: "Orbit".into(),
                target_session_id: "sess_a".into(),
                provider: "claude".into(),
                model: None,
                location: Some("/lab/orbit-a".into()),
                prompt: "Read HOST.txt".into(),
                target_online: true,
                target_revoked: false,
            })
            .unwrap();
        assert!(!replay_a);
        assert_eq!(del_a.status, "accepted");

        let (del_a_dup, replay_dup) = worker
            .dispatch_delegation(DispatchDelegationArgs {
                delegation_id: Some("del_other".into()),
                bot_id: "bot_harbor".into(),
                parent_request_id: "parent_1".into(),
                child_request_id: "child_req_a".into(),
                run_id: None,
                target_device_id: "dev_a".into(),
                target_device_name: Some("Desktop A".into()),
                target_workspace_id: "ws_orbit_a".into(),
                target_workspace_name: "Orbit".into(),
                target_session_id: "sess_a".into(),
                provider: "claude".into(),
                model: None,
                location: None,
                prompt: "Read HOST.txt".into(),
                target_online: true,
                target_revoked: false,
            })
            .unwrap();
        assert!(replay_dup);
        assert_eq!(del_a_dup.delegation_id, "del_orbit_a");

        let (del_b_off, _) = worker
            .dispatch_delegation(DispatchDelegationArgs {
                delegation_id: Some("del_orbit_b_off".into()),
                bot_id: "bot_harbor".into(),
                parent_request_id: "parent_1".into(),
                child_request_id: "child_req_b_off".into(),
                run_id: Some("run_b_off".into()),
                target_device_id: "dev_b".into(),
                target_device_name: Some("Remote B".into()),
                target_workspace_id: "ws_orbit_b".into(),
                target_workspace_name: "Orbit".into(),
                target_session_id: "sess_b".into(),
                provider: "codex".into(),
                model: None,
                location: Some("/lab/orbit-b".into()),
                prompt: "Read HOST.txt".into(),
                target_online: false,
                target_revoked: true,
            })
            .unwrap();
        assert_eq!(del_b_off.status, "offline_blocked");
        assert_eq!(del_b_off.target_device_id, "dev_b");

        worker
            .record_delegation_event(
                "del_orbit_a",
                "approval_request",
                &json!({
                    "approval_id": "apr_edit_a",
                    "tool": "file.write",
                    "summary": "Add one line to release checklist on A"
                }),
            )
            .unwrap();
    }

    let restarted = BotWorker::new(dir.path());
    let snap = restarted.snapshot(Some("bot_harbor"));
    assert_eq!(snap["reconciled_after_restart"], true);

    let approved = restarted
        .answer_delegation_approval("del_orbit_a", "apr_edit_a", "allow_once", None)
        .unwrap();
    assert_eq!(approved.status, "running");

    let replay_err = restarted
        .answer_delegation_approval("del_orbit_a", "apr_edit_a", "allow_once", None)
        .unwrap_err();
    assert!(replay_err.contains("already been answered"));
}
