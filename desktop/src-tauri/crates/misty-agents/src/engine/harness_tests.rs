use super::*;
use crate::engine::engine::EngineKind;

#[test]
fn the_default_sentinel_is_never_a_choice() {
    let selection = Selection::new(
        Some("Default".into()),
        Some(" high ".into()),
        Some(String::new()),
    );
    assert_eq!(selection.model, None);
    assert_eq!(selection.effort.as_deref(), Some("high"));
    assert_eq!(selection.service_tier, None);
}

#[test]
fn a_policy_names_its_mode() {
    let policy = RuntimePolicy::of(MistyMode::Plan, true);
    assert_eq!(policy.runtime, RuntimeMode::Supervised);
    assert_eq!(policy.mode(), MistyMode::Plan);
}

#[test]
fn answers_and_targets_serialize() {
    let answer = RequestAnswer::Approval(ApprovalDecision::DenyWithNote("no".into()));
    assert_eq!(
        serde_json::to_value(&answer).unwrap(),
        serde_json::json!({ "kind": "approval", "answer": { "decision": "deny_with_note", "note": "no" } })
    );
    let plan = RequestAnswer::Plan(PlanDecision::KeepPlanning {
        note: Some("more".into()),
    });
    let sent = serde_json::json!({ "kind": "plan", "answer": { "plan": "keep_planning", "note": "more" } });
    assert_eq!(serde_json::to_value(&plan).unwrap(), sent);
    assert_eq!(serde_json::from_value::<RequestAnswer>(sent).unwrap(), plan);
    assert_eq!(
        serde_json::from_value::<RequestAnswer>(
            serde_json::json!({ "kind": "plan", "answer": { "plan": "approve" } })
        )
        .unwrap(),
        RequestAnswer::Plan(PlanDecision::Approve)
    );
    let target = RollbackTarget::BeforeTurn {
        turn: TurnId::from("t"),
        native_turn: None,
        native_message: Some("uuid".into()),
    };
    assert_eq!(
        serde_json::to_value(&target).unwrap()["nativeMessage"],
        "uuid"
    );
    assert_eq!(
        AdapterError::Unsupported("fork a thread").to_string(),
        "This engine can't fork a thread."
    );
}

#[test]
fn turn_input_round_trips_for_turn_start_and_steer() {
    for intent in [InputIntent::TurnStart, InputIntent::Steer] {
        let input = TurnInput {
            turn: TurnId::from("turn-1"),
            text: "hello".into(),
            attachments: vec![],
            sender: "dev-phone".into(),
            intent,
        };
        let encoded = serde_json::to_string(&input).unwrap();
        let decoded: TurnInput = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, input);
    }
}

fn typed(text: &str) -> Option<Command> {
    command(text, crate::engine::providers::of(EngineKind::Claude))
}

#[test]
fn a_command_is_taken_only_when_it_is_the_whole_message() {
    assert_eq!(typed(" /stop "), Some(Command::Stop));
    assert_eq!(typed("/stop using tabs"), None);
    assert_eq!(typed("please /stop"), None);
    assert_eq!(typed("/Users/me/file.txt is broken"), None);
    assert_eq!(typed("//goal"), None);
    let title = "Fix the build".to_owned();
    assert_eq!(
        typed("/rename  Fix   the\nbuild"),
        Some(Command::Rename { title })
    );
}

#[test]
fn a_goal_can_come_before_or_after_its_words() {
    let set = |objective: &str| {
        Some(Command::Goal {
            goal: GoalCommand::Set {
                objective: objective.to_owned(),
            },
        })
    };
    assert_eq!(typed("/goal ship it"), set("ship it"));
    assert_eq!(typed("ship it /goal"), set("ship it"));
    let goal = GoalCommand::Resume;
    assert_eq!(typed("/goal continue"), Some(Command::Goal { goal }));
}

#[test]
fn a_loop_reads_how_often_it_repeats() {
    let start = |prompt: &str, every_minutes| {
        Some(Command::Loop {
            repeat: LoopCommand::Start {
                prompt: prompt.to_owned(),
                every_minutes,
            },
        })
    };
    assert_eq!(typed("/loop 10m check it"), start("check it", Some(10)));
    assert_eq!(
        typed("/loop every 2 hours check it"),
        start("check it", Some(120))
    );
    assert_eq!(typed("/loop 99999 days x"), start("x", Some(MOST_MINUTES)));
    assert_eq!(
        typed("/loop 3 files at a time"),
        start("3 files at a time", None)
    );
    assert_eq!(typed("/loop check it"), start("check it", None));
    let repeat = LoopCommand::Stop;
    assert_eq!(typed("/loop off"), Some(Command::Loop { repeat }));
}

#[test]
fn an_agent_keeps_its_own_command_of_the_same_name() {
    let text = "/goal Ship It".to_owned();
    assert_eq!(typed("/claude:goal Ship It"), Some(Command::Tell { text }));
    assert_eq!(typed("/plugin:goal ship it"), None);
}

#[test]
fn compact_is_offered_only_where_the_agent_takes_it() {
    let has = |kind| {
        commands(crate::engine::providers::of(kind))
            .iter()
            .any(|listed| listed.name == "compact")
    };
    assert!(has(EngineKind::Claude) && has(EngineKind::Codex) && has(EngineKind::PI));
    assert!(!has(EngineKind::GROK));
    let grok = crate::engine::providers::of(EngineKind::GROK);
    assert_eq!(command("/compact", grok), None);
}
