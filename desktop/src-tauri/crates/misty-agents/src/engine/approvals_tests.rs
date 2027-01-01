use super::*;

fn ask(rule: Option<&str>) -> AskContext {
    AskContext {
        engine: EngineKind::Claude,
        thread: ThreadId::from("th1"),
        kind: RequestKind::Command,
        rule: rule.map(str::to_owned),
    }
}

#[test]
fn without_a_grant_everything_asks() {
    let grants = Grants::default();
    assert_eq!(grants.find(&ask(Some("Bash(ls)"))), None);
    assert_eq!(grants.find(&ask(None)), None);
}

#[test]
fn a_thread_grant_answers_the_same_rule_in_the_same_thread_only() {
    let mut grants = Grants::default();
    let first = ask(Some("Bash(npm test:*)"));
    assert!(grants
        .record(&first, &ApprovalDecision::AllowThread, 10)
        .is_none());
    let grant = &grants.all()[0];
    assert_eq!(grant.scope, GrantScope::Thread);
    assert_eq!(grant.thread, Some(ThreadId::from("th1")));
    assert_eq!(
        grants.find(&first).map(|grant| grant.scope),
        Some(GrantScope::Thread)
    );
    let mut other_thread = first.clone();
    other_thread.thread = ThreadId::from("th2");
    assert_eq!(grants.find(&other_thread), None);
    let mut other_rule = first.clone();
    other_rule.rule = Some("Bash(rm:*)".into());
    assert_eq!(grants.find(&other_rule), None);
    let mut other_kind = first.clone();
    other_kind.kind = RequestKind::FileChange;
    assert_eq!(grants.find(&other_kind), None);
    let mut other_engine = first.clone();
    other_engine.engine = EngineKind::Codex;
    assert_eq!(grants.find(&other_engine), None);
}

#[test]
fn an_always_grant_answers_every_thread_until_it_is_removed() {
    let mut grants = Grants::default();
    let first = ask(Some("Bash(git status)"));
    grants
        .record(&first, &ApprovalDecision::AllowAlways, 10)
        .unwrap();
    let mut new_thread = first.clone();
    new_thread.thread = ThreadId::from("th9");
    assert_eq!(
        grants.find(&new_thread).map(|grant| grant.scope),
        Some(GrantScope::Always)
    );
    let grant = grants.all()[0].clone();
    assert!(grants.remove(&grant));
    assert_eq!(grants.find(&first), None);
}

#[test]
fn no_grant_without_a_rule_or_for_other_decisions() {
    let mut grants = Grants::default();
    assert!(grants
        .record(&ask(None), &ApprovalDecision::AllowAlways, 1)
        .is_none());
    assert!(grants
        .record(&ask(Some("  ")), &ApprovalDecision::AllowThread, 1)
        .is_none());
    for decision in [
        ApprovalDecision::AllowOnce,
        ApprovalDecision::Deny,
        ApprovalDecision::DenyWithNote("no".into()),
        ApprovalDecision::Cancel,
    ] {
        assert!(grants.record(&ask(Some("x")), &decision, 1).is_none());
    }
    assert!(grants.all().is_empty());
}

#[test]
fn recording_the_same_grant_twice_keeps_one() {
    let mut grants = Grants::default();
    grants.record(&ask(Some("x")), &ApprovalDecision::AllowThread, 1);
    grants.record(&ask(Some("x")), &ApprovalDecision::AllowThread, 2);
    assert_eq!(grants.all().len(), 1);
}

#[test]
fn options_pick_by_kind_and_keep_native_ids() {
    let options = vec![
        ApprovalOption {
            id: "proceed_once".into(),
            label: "Allow".into(),
            warning: None,
            kind: OptionKind::from_acp("allow_once"),
        },
        ApprovalOption {
            id: "proceed_always".into(),
            label: "Always".into(),
            warning: None,
            kind: OptionKind::from_acp("allow_always"),
        },
        ApprovalOption {
            id: "cancel".into(),
            label: "Reject".into(),
            warning: None,
            kind: OptionKind::from_acp("reject_once"),
        },
    ];
    let id = |decision| pick_option(&options, &decision).map(|o| o.id.clone());
    assert_eq!(id(ApprovalDecision::AllowOnce).unwrap(), "proceed_once");
    assert_eq!(id(ApprovalDecision::AllowThread).unwrap(), "proceed_always");
    assert_eq!(id(ApprovalDecision::AllowAlways).unwrap(), "proceed_always");
    assert_eq!(id(ApprovalDecision::Deny).unwrap(), "cancel");
    assert_eq!(
        id(ApprovalDecision::DenyWithNote("n".into())).unwrap(),
        "cancel"
    );
    assert_eq!(id(ApprovalDecision::Cancel), None);
    let once_only = vec![options[0].clone()];
    assert_eq!(
        pick_option(&once_only, &ApprovalDecision::AllowThread).map(|o| o.id.as_str()),
        Some("proceed_once")
    );
}

#[test]
fn decline_messages_carry_the_note() {
    assert_eq!(declined_message(None), DECLINED);
    assert_eq!(declined_message(Some("  ")), DECLINED);
    assert_eq!(
        declined_message(Some("Use Read instead")),
        "The person declined this tool call and said:\nUse Read instead"
    );
}

#[test]
fn only_the_sender_steers_or_stops() {
    assert!(may_steer_or_stop("ana", "ana"));
    assert!(!may_steer_or_stop("ana", "ben"));
    assert!(!may_steer_or_stop("", ""));
}

#[test]
fn same_owner_devices_and_automated_turns_may_be_stopped_or_steered() {
    let mac = owner_scoped_sender("alice", "dev_mac");
    let iphone = owner_scoped_sender("alice", "dev_iphone");
    let bob_phone = owner_scoped_sender("bob", "dev_iphone");
    assert!(may_steer_or_stop(&mac, &iphone));
    assert!(!may_steer_or_stop(&mac, &bob_phone));
    // The app names its person by account alone.
    assert!(may_steer_or_stop("alice", &iphone));
    assert!(!may_steer_or_stop("alice", &bob_phone));
    assert!(!same_owner("", &iphone));
    assert!(may_steer_or_stop("schedule", "dev_iphone"));
    assert!(may_steer_or_stop("automation:nightly", "dev_mac"));
    assert!(may_steer_or_stop("bot:researcher", "dev_mac"));
    assert!(!may_steer_or_stop("schedule", ""));
    assert!(may_owner_steer_or_stop("dev_mac", "dev_iphone", true));
    assert!(!may_owner_steer_or_stop("dev_mac", "dev_iphone", false));
}

#[test]
fn decisions_serialize_with_their_note() {
    let answer = ApprovalAnswer {
        decision: ApprovalDecision::DenyWithNote("not that".into()),
        by_user: "ana".into(),
        at_ms: 5,
    };
    let value = serde_json::to_value(&answer).unwrap();
    assert_eq!(
        value,
        serde_json::json!({ "decision": "deny_with_note", "note": "not that", "byUser": "ana", "atMs": 5 })
    );
    let back: ApprovalAnswer = serde_json::from_value(value).unwrap();
    assert_eq!(back, answer);
    assert_eq!(
        serde_json::to_value(ApprovalDecision::AllowOnce).unwrap(),
        serde_json::json!({ "decision": "allow_once" })
    );
    assert_eq!(
        serde_json::to_value(RequestKind::FileChange).unwrap(),
        serde_json::json!("file-change")
    );
}
