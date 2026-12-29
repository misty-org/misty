use serde_json::json;

use super::*;
use crate::engine::approvals::ApprovalDecision;

fn item(body: ItemBody) -> Item {
    Item::new(
        ItemId::from("i1"),
        ThreadId::from("th"),
        TurnId::from("t"),
        0,
        body,
    )
}

#[test]
fn an_item_serializes_flat_with_its_type() {
    let value = serde_json::to_value(item(ItemBody::AssistantMessage {
        text: "Hi".into(),
        streaming: true,
    }))
    .unwrap();
    assert_eq!(value["type"], "assistant_message");
    assert_eq!(value["text"], "Hi");
    assert_eq!(value["streaming"], true);
    assert_eq!(value["threadId"], "th");
    assert_eq!(value["turnId"], "t");
    assert_eq!(value["status"], "running");
    let back: Item = serde_json::from_value(value).unwrap();
    assert_eq!(back.kind(), "assistant_message");
}

#[test]
fn plan_review_ids_are_camel_case_and_legacy_journals_still_load() {
    let waiting: PlanReviewState =
        serde_json::from_value(json!({"state":"waiting","request_id":"q"})).unwrap();
    assert_eq!(serde_json::to_value(waiting).unwrap()["requestId"], "q");
    let approved: PlanReviewState =
        serde_json::from_value(json!({"state":"approved","by_user":"me"})).unwrap();
    assert_eq!(serde_json::to_value(approved).unwrap()["byUser"], "me");
}

#[test]
fn nested_fields_are_camel_case_and_round_trip() {
    let original = item(ItemBody::ApprovalRequest {
        request_id: RequestId::from("r1"),
        kind: RequestKind::Command,
        prompt: "Run npm test".into(),
        reason: None,
        options: vec![],
        target_item: Some(ItemId::from("i0")),
        action: None,
        answer: Some(ApprovalAnswer {
            decision: ApprovalDecision::AllowOnce,
            by_user: "ana".into(),
            at_ms: 1,
        }),
    });
    let value = serde_json::to_value(&original).unwrap();
    assert_eq!(value["requestId"], "r1");
    assert_eq!(value["targetItem"], "i0");
    assert_eq!(value["kind"], "command");
    assert_eq!(value["status"], "waiting");
    assert_eq!(value["answer"]["decision"], "allow_once");
    let back: Item = serde_json::from_value(value).unwrap();
    assert_eq!(back, original);
}

#[test]
fn every_body_round_trips() {
    let bodies = vec![
        ItemBody::UserMessage {
            text: "hi".into(),
            attachments: vec![Attachment {
                name: "a.png".into(),
                mime: Some("image/png".into()),
                path: None,
                data: None,
            }],
            intent: InputIntent::Steer,
            sender: Some("ana".into()),
        },
        ItemBody::Reasoning {
            text: "think".into(),
            streaming: false,
        },
        ItemBody::ProposedPlan {
            plan_id: "p".into(),
            markdown: "# Plan".into(),
            streaming: false,
            review: PlanReviewState::KeepPlanning {
                note: Some("more".into()),
                by_user: None,
            },
        },
        ItemBody::TodoList {
            steps: vec![TodoStep {
                id: "1".into(),
                text: "Do".into(),
                status: TodoStatus::Running,
                note: None,
                depth: 0,
            }],
            explanation: None,
        },
        ItemBody::Command {
            command: "ls".into(),
            cwd: None,
            output: Some("a".into()),
            output_truncated: false,
            exit_code: Some(0),
            failed_output: false,
        },
        ItemBody::FileChange {
            path: "a.rs".into(),
            changes: vec![FileChangeDetail {
                path: "a.rs".into(),
                kind: FileChangeKind::Update,
                move_to: None,
                diff: Some("@@".into()),
            }],
            additions: Some(1),
            deletions: Some(2),
            diff: None,
        },
        ItemBody::FileRead {
            path: "a.rs".into(),
            range: Some((1, 20)),
        },
        ItemBody::Search {
            kind: SearchKind::Web,
            queries: vec!["rust".into()],
            results: vec![SearchResult {
                title: None,
                location: "https://example.com".into(),
                snippet: None,
            }],
        },
        ItemBody::Tool {
            name: "fetch".into(),
            server: Some("misty".into()),
            input: json!({ "a": 1 }),
            output: None,
            pictures: vec![],
        },
        ItemBody::InputRequest {
            request_id: RequestId::from("q"),
            questions: vec![Question {
                id: "q1".into(),
                header: None,
                question: "Which?".into(),
                options: vec![QuestionOption {
                    id: None,
                    label: "A".into(),
                    description: None,
                    preview: None,
                }],
                multiple: false,
                free_text: true,
            }],
            answers: None,
            by_user: None,
        },
        ItemBody::Checkpoint {
            checkpoint_id: "c".into(),
            files: vec![],
        },
        ItemBody::Compaction {
            before_tokens: Some(10),
            after_tokens: Some(2),
            summary: None,
        },
        ItemBody::Subagent {
            subagent_id: "s".into(),
            prompt: "go".into(),
            progress: None,
            result: None,
        },
        ItemBody::InterruptRequest {
            by_user: "ana".into(),
            unresponsive_at_ms: Some(3),
        },
        ItemBody::InterruptResult {
            message: "stopped".into(),
        },
        ItemBody::Notice {
            level: NoticeLevel::Warning,
            message: "Retrying".into(),
        },
        ItemBody::Error {
            failure: Failure::new(crate::engine::output::FailureClass::UsageLimit, "limit"),
            retry: None,
        },
    ];
    for body in bodies {
        let kind = body.kind();
        let original = item(body);
        let value = serde_json::to_value(&original).unwrap();
        assert_eq!(value["type"], kind);
        let back: Item = serde_json::from_value(value).unwrap();
        assert_eq!(back, original, "{kind}");
    }
}

#[test]
fn requests_start_waiting_and_settle_as_cancelled() {
    let mut request = item(ItemBody::InputRequest {
        request_id: RequestId::from("q"),
        questions: vec![],
        answers: None,
        by_user: None,
    });
    assert_eq!(request.status, ItemStatus::Waiting);
    assert!(request.settle(ItemStatus::Interrupted, 9));
    assert_eq!(request.status, ItemStatus::Cancelled);
    assert_eq!(request.completed_at_ms, Some(9));
    assert!(!request.settle(ItemStatus::Failed, 10));
    assert_eq!(request.status, ItemStatus::Cancelled);
}

#[test]
fn settling_stops_streaming() {
    let mut message = item(ItemBody::AssistantMessage {
        text: "par".into(),
        streaming: true,
    });
    message.push_text("tial");
    assert!(message.settle(ItemStatus::Interrupted, 4));
    assert_eq!(message.status, ItemStatus::Interrupted);
    assert_eq!(
        message.body,
        ItemBody::AssistantMessage {
            text: "partial".into(),
            streaming: false
        }
    );
}

#[test]
fn command_output_keeps_only_its_tail() {
    let mut command = item(ItemBody::Command {
        command: "yes".into(),
        cwd: None,
        output: None,
        output_truncated: false,
        exit_code: None,
        failed_output: false,
    });
    command.push_output(&"a".repeat(COMMAND_OUTPUT_CAP));
    command.push_text("end");
    let ItemBody::Command {
        output,
        output_truncated,
        ..
    } = &command.body
    else {
        unreachable!()
    };
    let output = output.as_deref().unwrap();
    assert_eq!(output.len(), COMMAND_OUTPUT_CAP);
    assert!(output.ends_with("end"));
    assert!(output_truncated);
}

#[test]
fn terminal_statuses() {
    assert!(ItemStatus::Completed.is_terminal());
    assert!(ItemStatus::Interrupted.is_terminal());
    assert!(!ItemStatus::Waiting.is_terminal());
    assert!(!ItemStatus::Running.is_terminal());
}
