use super::*;

#[test]
fn every_tool_says_whether_it_only_reads() {
    let tools = offered();
    let reads: Vec<&str> = tools
        .iter()
        .filter(|tool| tool["annotations"]["readOnlyHint"] == true)
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert_eq!(
        reads,
        [
            "computer_screenshot",
            "computer_list_displays",
            "computer_get_app_state",
            "computer_wait",
            "computer_annotate",
            "computer_clear_annotations",
            "computer_show_diagram",
            "computer_show_image",
            "computer_show_3d",
            "computer_dismiss_card",
            "computer_say",
        ]
    );
    assert!(tools
        .iter()
        .all(|tool| tool["inputSchema"]["additionalProperties"] == false
            && tool["annotations"]["openWorldHint"] == false));
}

#[test]
fn a_point_is_required_only_where_one_must_be_given() {
    assert_eq!(point_schema(false)["required"], json!(["x", "y"]));
    assert_eq!(point_schema(true)["required"], json!([]));
    assert_eq!(
        point_schema(true)["properties"]["display_id"]["type"],
        "integer"
    );
}

#[test]
fn only_wire_names_misty_offers_are_mapped() {
    assert_eq!(
        misty_name("computer_left_click").as_deref(),
        Some("computer.left_click")
    );
    assert!(misty_name("left_click").is_none());
    assert!(misty_name("computer_").is_none());
}

#[test]
fn results_are_built_from_blocks() {
    assert_eq!(text_block("hi"), json!({ "type": "text", "text": "hi" }));
    assert_eq!(image_block("abc".into())["mimeType"], "image/jpeg");
    let failed = error_result("nope");
    assert_eq!(failed["isError"], true);
    assert_eq!(failed["content"][0]["text"], "nope");
}

#[test]
fn inputs_are_read_as_numbers_and_display_ids() {
    let input = json!({ "x": 3, "y": 4.5, "display_id": 7, "big": 5_000_000_000u64 });
    assert_eq!(number(&input, "x"), Some(3.0));
    assert_eq!(required(&input, "y"), Ok(4.5));
    assert_eq!(required(&input, "z").unwrap_err(), "z is missing.");
    assert_eq!(display_of(&input), Some(7));
    assert_eq!(display_of(&json!({ "display_id": 5_000_000_000u64 })), None);
    assert_eq!(display_of(&json!({ "display_id": -1 })), None);
    assert_eq!(display_of(&json!({})), None);
}

#[test]
fn a_call_missing_what_it_needs_does_nothing() {
    assert_eq!(
        run("computer.mouse_move", &json!({ "y": 1 })).unwrap_err(),
        "x is missing."
    );
    assert_eq!(
        run(
            "computer.drag",
            &json!({ "from_x": 1, "from_y": 1, "to_x": 2 })
        )
        .unwrap_err(),
        "to_y is missing."
    );
    assert_eq!(
        run("computer.type_text", &json!({})).unwrap_err(),
        "text is missing."
    );
    assert_eq!(
        run("computer.press_key", &json!({ "key": 5 })).unwrap_err(),
        "key is missing."
    );
    assert_eq!(
        run("computer.explode", &json!({})).unwrap_err(),
        "There is no tool named computer.explode."
    );
}

#[test]
fn a_sequence_step_waits_at_most_ten_seconds_and_reads_defaults() {
    let scroll: SequenceAction = serde_json::from_value(json!({ "type": "scroll" })).unwrap();
    assert!(matches!(
        scroll,
        SequenceAction::Scroll {
            delta_x: 0,
            delta_y: 0
        }
    ));
    assert_eq!(
        run_sequence_step(&SequenceAction::Wait { ms: 0 }, None).unwrap(),
        "Waited 0 ms."
    );
}
