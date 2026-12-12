use super::*;
use engine::approvals::{ApprovalDecision, AskContext};
use engine::{EngineKind, ThreadId};

fn ask(channel: &str, member: &str, rule: &str) -> AskContext {
    AskContext {
        engine: EngineKind::Claude,
        thread: ThreadId::from("t1"),
        channel: channel.into(),
        member: member.into(),
        kind: RequestKind::Command,
        rule: Some(rule.into()),
        misty_tool: false,
    }
}

#[test]
fn a_channel_lists_only_its_own_always_grants_for_that_person() {
    let mut grants = Grants::default();
    grants.record(
        &ask("c1", "ana", "Bash(ls)"),
        &ApprovalDecision::AllowAlways,
        10,
    );
    grants.record(
        &ask("c1", "ben", "Bash(ls)"),
        &ApprovalDecision::AllowAlways,
        11,
    );
    grants.record(
        &ask("c2", "ana", "Bash(pwd)"),
        &ApprovalDecision::AllowAlways,
        12,
    );
    grants.record(
        &ask("c1", "ana", "Bash(rm)"),
        &ApprovalDecision::AllowThread,
        13,
    );
    let listed = list_in(&grants, "c1", "ana");
    assert_eq!(
        listed,
        vec![AlwaysGrant {
            engine: "claude",
            kind: RequestKind::Command,
            rule: "Bash(ls)".into(),
            created_ms: 10,
        }]
    );
}

#[test]
fn removing_an_always_grant_asks_again_and_leaves_the_rest() {
    let mut grants = Grants::default();
    grants.record(
        &ask("c1", "ana", "Bash(ls)"),
        &ApprovalDecision::AllowAlways,
        10,
    );
    grants.record(
        &ask("c1", "ben", "Bash(ls)"),
        &ApprovalDecision::AllowAlways,
        11,
    );
    assert!(!remove_in(
        &mut grants,
        "c1",
        "ana",
        "codex",
        RequestKind::Command,
        "Bash(ls)"
    ));
    assert!(remove_in(
        &mut grants,
        "c1",
        "ana",
        "claude",
        RequestKind::Command,
        "Bash(ls)"
    ));
    assert!(grants.find(&ask("c1", "ana", "Bash(ls)")).is_none());
    assert!(grants.find(&ask("c1", "ben", "Bash(ls)")).is_some());
}
