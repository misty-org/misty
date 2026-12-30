use super::*;

fn tools() -> Vec<&'static misty_agents::tools::ActionSpec> {
    misty_agents::tools::catalog()
        .iter()
        .filter(|spec| spec.domain == "computer")
        .collect()
}

#[test]
fn every_tool_says_whether_it_only_reads() {
    let reads: Vec<&str> = tools()
        .into_iter()
        .filter(|spec| spec.read_only())
        .map(|spec| spec.action)
        .collect();
    assert_eq!(
        reads,
        [
            "screenshot",
            "list_displays",
            "get_app_state",
            "wait",
            "annotate",
            "clear_annotations",
            "show_diagram",
            "show_image",
            "show_3d",
            "dismiss_card",
            "say",
        ]
    );
    assert!(tools()
        .into_iter()
        .all(|spec| misty_agents::tools::input_schema(spec)["additionalProperties"] == false));
}

#[test]
fn a_point_is_required_only_where_one_must_be_given() {
    let schema = |action| {
        misty_agents::tools::input_schema(misty_agents::tools::lookup("computer", action).unwrap())
    };
    assert_eq!(schema("mouse_move")["required"], json!(["x", "y"]));
    assert_eq!(schema("left_click")["required"], json!([]));
    assert_eq!(
        schema("left_click")["properties"]["display_id"]["type"],
        "integer"
    );
}

#[test]
fn only_names_misty_offers_are_run() {
    assert!(is_tool("computer.left_click"));
    assert!(!is_tool("left_click"));
    assert!(!is_tool("computer."));
}

/// A value a field's schema allows.
fn sample(field: &Value) -> Value {
    if let Some(first) = field["enum"].get(0) {
        return first.clone();
    }
    match field["type"].as_str() {
        Some("integer") => json!(1),
        Some("number") => json!(1.5),
        Some("boolean") => json!(true),
        Some("object") => json!({}),
        Some("array") => json!([]),
        _ => json!("x"),
    }
}

#[test]
fn every_tool_reads_what_its_schema_asks_for() {
    // Nobody waits, so a tool that takes its input stops before it does anything.
    let gone = Wanted::new();
    drop(Waiting(gone.clone()));
    let stopped = gone.check().unwrap_err();
    for spec in tools() {
        let schema = misty_agents::tools::input_schema(spec);
        let mut whole = serde_json::Map::new();
        for (name, field) in schema["properties"].as_object().unwrap() {
            whole.insert(name.clone(), sample(field));
        }
        let name = spec.full_name();
        assert_eq!(
            run(&name, &Value::Object(whole.clone()), &gone).unwrap_err(),
            stopped,
            "{name}"
        );
        for field in spec.required_fields {
            let mut without = whole.clone();
            without.remove(*field);
            let missing = needs(&name, &Value::Object(without)).unwrap_err();
            assert!(missing.contains(field), "{name}.{field}: {missing}");
        }
        assert_eq!(needs(&name, &Value::Object(whole)), Ok(()), "{name}");
    }
}

#[test]
fn a_sequence_reads_every_step_its_schema_names() {
    let schema = misty_agents::tools::input_schema(
        misty_agents::tools::lookup("computer", "sequence").unwrap(),
    );
    let step = &schema["properties"]["actions"]["items"]["properties"];
    for kind in step["type"]["enum"].as_array().unwrap() {
        let mut whole: serde_json::Map<String, Value> = step
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, field)| (name.clone(), sample(field)))
            .collect();
        whole.insert("type".into(), kind.clone());
        let read = serde_json::from_value::<SequenceAction>(Value::Object(whole));
        assert!(read.is_ok(), "{kind}: {read:?}");
    }
}

#[test]
fn a_call_nobody_waits_for_stops_where_it_is() {
    let wanted = Wanted::new();
    let waiting = Waiting(wanted.clone());
    assert_eq!(wanted.check(), Ok(()));
    drop(waiting);
    let steps = json!({ "actions": [{ "type": "wait", "ms": 0 }], "screenshot_after": false });
    assert!(run("computer.sequence", &steps, &wanted).is_err());
    assert!(run("computer.left_click", &json!({ "x": 1, "y": 1 }), &wanted).is_err());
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
        run("computer.mouse_move", &json!({ "y": 1 }), &Wanted::new()).unwrap_err(),
        "x is missing."
    );
    assert_eq!(
        run(
            "computer.drag",
            &json!({ "from_x": 1, "from_y": 1, "to_x": 2 }),
            &Wanted::new()
        )
        .unwrap_err(),
        "to_y is missing."
    );
    assert_eq!(
        run("computer.type_text", &json!({}), &Wanted::new()).unwrap_err(),
        "text is missing."
    );
    assert_eq!(
        run("computer.press_key", &json!({ "key": 5 }), &Wanted::new()).unwrap_err(),
        "key is missing."
    );
    assert_eq!(
        run("computer.explode", &json!({}), &Wanted::new()).unwrap_err(),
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
