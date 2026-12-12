#![allow(
    clippy::disallowed_methods,
    reason = "tests make a throwaway Grok home"
)]
use super::*;

#[test]
fn exit_requests_are_read_with_or_without_the_extension_mark() {
    assert!(is_exit_plan("_x.ai/exit_plan_mode"));
    assert!(is_exit_plan("x.ai/exit_plan_mode"));
    assert!(!is_exit_plan(ASK_METHOD));
}

#[test]
fn launch_puts_misty_s_own_rules_before_the_agent_command() {
    let extra: Vec<OsString> = vec!["--deny".into(), "Read(/x/**)".into()];
    let args: Vec<String> = args(true, Some("grok-4.7"), Some("high"), &extra)
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        args,
        [
            "--deny",
            "Read(/x/**)",
            "agent",
            "--no-leader",
            "--always-approve",
            "-m",
            "grok-4.7",
            "--effort",
            "high",
            "stdio"
        ]
    );
    assert!(env(true)
        .iter()
        .any(|(key, value)| key == "GROK_SANDBOX" && value == "workspace"));
    assert!(!env(false).iter().any(|(key, _)| key == "GROK_SANDBOX"));
}

#[test]
fn questions_keep_their_labels_and_answers_are_checked() {
    let questions = questions(&json!({ "questions": [
        { "question": "Which?", "options": [{ "label": "A", "description": "first" }], "multiSelect": true },
    ]}));
    assert_eq!(questions[0].header.as_deref(), Some("Q1"));
    assert!(questions[0].multiple);
    assert_eq!(
        questions[0].options[0].description.as_deref(),
        Some("first")
    );
    assert!(question_answer(Some(&json!({ "Which?": 3 }))).is_err());
    assert_eq!(
        question_answer(None).unwrap(),
        json!({ "outcome": "cancelled" })
    );
}

#[test]
fn an_empty_plan_still_opens_a_card() {
    let (plan, native) = plan_of(&json!({ "planContent": "  " }), "r");
    assert_eq!(plan, NO_PLAN);
    assert_eq!(native, "r");
}

#[test]
fn saved_plan_state_is_read_from_grok_s_own_flag_only() {
    let home = tempfile::tempdir().unwrap();
    let session = home.path().join("sessions/folder/s1");
    std::fs::create_dir_all(&session).unwrap();
    std::fs::write(session.join("plan_mode.json"), r#"{"active": true}"#).unwrap();
    assert!(saved_plan_on(home.path(), "s1"));
    assert!(!saved_plan_on(home.path(), "s2"));
    assert!(!saved_plan_on(home.path(), "../s1"));
    assert_eq!(
        super::home(&[("HOME".into(), "/h".into())]),
        Some(PathBuf::from("/h/.grok"))
    );
}
