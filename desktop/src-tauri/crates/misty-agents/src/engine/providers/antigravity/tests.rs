use super::*;
use crate::engine::engine::AcpFlavor;
use crate::engine::providers::acp::agent::Flavor;
use crate::engine::providers::acp::forms::{self, form_answer, questions, Asks};

fn fields(params: &Value) -> Option<Vec<Value>> {
    forms::fields(params, Asks::Title)
}

const GRILL_ME_FORM: &str = r#"{"sessionId":"12284063-2e04-453e-816d-3dfe1ab05637","toolCallId":"call_17883791242525095433","mode":"form","message":"The agent has a question.","requestedSchema":{"type":"object","properties":{"q1":{"type":"string","title":"What should the filename and initial content of this tiny text file be?","oneOf":[{"const":"1","title":"(Recommended) hello.txt with \"Hello, world!\""},{"const":"2","title":"notes.txt with a brief placeholder"},{"const":"3","title":"README.md with a project title"}]},"q1_other":{"type":"string","title":"Other","description":"Optional free-form answer to: What should the filename and initial content of this tiny text file be?"}}}}"#;

const QUESTION: &str = "What should the filename and initial content of this tiny text file be?";

fn form() -> Vec<Value> {
    fields(&serde_json::from_str(GRILL_ME_FORM).unwrap()).expect("a form Misty reads")
}

#[test]
fn a_captured_question_form_becomes_one_card_question() {
    let fields = form();
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0]["question"], QUESTION);
    assert_eq!(fields[0]["values"], json!(["1", "2", "3"]));
    assert_eq!(fields[0]["other"], "q1_other");
    let questions = questions(&fields);
    assert_eq!(questions[0].options.len(), 3);
    assert!(questions[0].free_text);
    assert!(!questions[0].multiple);
}

#[test]
fn a_picked_label_answers_with_its_value() {
    let fields = Value::Array(form());
    let picked = form_answer(
        &fields,
        Some(&json!({ QUESTION: "notes.txt with a brief placeholder" })),
    )
    .unwrap();
    assert_eq!(picked, json!({"action": "accept", "content": {"q1": "2"}}));
    let own = form_answer(&fields, Some(&json!({ QUESTION: "todo.txt, empty" }))).unwrap();
    assert_eq!(own["content"], json!({"q1_other": "todo.txt, empty"}));
    assert_eq!(
        form_answer(&fields, None).unwrap(),
        json!({"action": "cancel"})
    );
}

#[test]
fn several_questions_keep_their_order_and_a_multi_select_takes_a_list() {
    let params = json!({"mode": "form", "message": "The agent has a question.", "requestedSchema": {
    "type": "object", "properties": {
        "q10": {"type": "string", "title": "Tenth?"},
        "q2": {"type": "array", "title": "Which parts?", "items": {"anyOf": [
            {"const": "1", "title": "Header"}, {"const": "2", "title": "Footer"}]}},
        "q2_other": {"type": "string", "title": "Other"},
    }}});
    let fields = fields(&params).unwrap();
    let order: Vec<&str> = fields.iter().map(|f| f["key"].as_str().unwrap()).collect();
    assert_eq!(order, ["q2", "q10"]);
    let answers = json!({"Which parts?": ["Footer", "Header", "Sidebar"], "Tenth?": "yes"});
    let content = form_answer(&Value::Array(fields), Some(&answers)).unwrap();
    assert_eq!(
        content["content"],
        json!({"q2": ["2", "1"], "q2_other": "Sidebar", "q10": "yes"})
    );
}

#[test]
fn a_form_misty_cannot_read_is_declined() {
    assert!(fields(&json!({"mode": "url", "url": "https://example.com"})).is_none());
    assert!(fields(&json!({"mode": "form", "requestedSchema": {"properties": {}}})).is_none());
    let strict = json!([{ "key": "q1", "question": "Pick", "options": [{"label": "A"}],
        "values": ["1"], "multiSelect": false, "other": null }]);
    assert!(form_answer(&strict, Some(&json!({"Pick": "B"}))).is_err());
}

#[test]
fn a_served_model_is_named_as_agy_models_names_it() {
    assert_eq!(
        served(Some("gemini-3.8-flash".into()), Some("low".into())),
        (Some("gemini-3.8-flash-low".into()), None)
    );
    assert_eq!(
        served(Some("gemini-3.8-flash-high".into()), Some("low".into())),
        (Some("gemini-3.8-flash-high".into()), Some("low".into()))
    );
}

#[test]
fn effort_goes_to_the_nearest_level_the_model_offers() {
    let options = json!([{"id": "thought_level", "category": "thought_level", "options": [
        {"value": "low"}, {"value": "medium"}, {"value": "high"}]}]);
    assert_eq!(nearest_level("medium", &options).as_deref(), Some("medium"));
    assert_eq!(nearest_level("max", &options).as_deref(), Some("high"));
    assert_eq!(nearest_level("minimal", &options).as_deref(), Some("low"));
    assert_eq!(nearest_level("high", &json!([{"id": "model"}])), None);
    assert!(encodes_effort("gemini-3.8-flash-high"));
    assert!(!encodes_effort("claude-sonnet-4-6"));
}

#[test]
fn launch_and_handshake_carry_agy_s_own_switches() {
    let args: Vec<String> = args(true, &[PathBuf::from("/a"), PathBuf::from("/a")], &[])
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        args,
        [
            "acp",
            "--process-per-session",
            "--sandbox",
            "--add-dir",
            "/a"
        ]
    );
    let agent = json!({"agentCapabilities": {"loadSession": true}});
    assert_eq!(
        mcp_capable(&agent)["agentCapabilities"]["mcpCapabilities"]["http"],
        true
    );
    assert_eq!(
        Flavor(AcpFlavor::Agy).initialize()["clientCapabilities"]["elicitation"],
        json!({"form": {}})
    );
}
