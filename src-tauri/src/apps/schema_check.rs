use serde_json::Value;

fn type_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(number) if number.is_i64() || number.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn fits(wanted: &Value, actual: &str) -> bool {
    let one = |kind: &Value| {
        kind.as_str()
            .is_some_and(|kind| kind == actual || (kind == "number" && actual == "integer"))
    };
    match wanted {
        Value::Array(kinds) => kinds.iter().any(one),
        kind => one(kind),
    }
}

fn named(at: &str, name: &str) -> String {
    if at.is_empty() {
        name.to_owned()
    } else {
        format!("{at}.{name}")
    }
}

fn check(schema: &Value, value: &Value, at: &str, problems: &mut Vec<String>) {
    let Some(schema) = schema.as_object() else {
        return;
    };
    let place = if at.is_empty() { "the input" } else { at };
    let actual = type_of(value);
    if let Some(wanted) = schema.get("type") {
        if !fits(wanted, actual) {
            problems.push(format!(
                "{place} should be {}, not {actual}.",
                match wanted {
                    Value::Array(kinds) => kinds
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(" or "),
                    kind => kind.as_str().unwrap_or("something else").to_owned(),
                }
            ));
            return;
        }
    }
    if let Some(options) = schema.get("enum").and_then(Value::as_array) {
        if !options.contains(value) {
            let listed: Vec<String> = options.iter().map(Value::to_string).collect();
            problems.push(format!("{place} should be one of {}.", listed.join(", ")));
        }
    }
    if let Value::String(text) = value {
        let length = text.chars().count() as u64;
        if schema
            .get("minLength")
            .and_then(Value::as_u64)
            .is_some_and(|min| length < min)
        {
            problems.push(format!("{place} is too short."));
        }
        if schema
            .get("maxLength")
            .and_then(Value::as_u64)
            .is_some_and(|max| length > max)
        {
            problems.push(format!("{place} is too long."));
        }
    }
    if let Some(number) = value.as_f64() {
        if let Some(min) = schema
            .get("minimum")
            .and_then(Value::as_f64)
            .filter(|min| number < *min)
        {
            problems.push(format!("{place} should be at least {min}."));
        }
        if let Some(max) = schema
            .get("maximum")
            .and_then(Value::as_f64)
            .filter(|max| number > *max)
        {
            problems.push(format!("{place} should be at most {max}."));
        }
    }
    if let Value::Array(items) = value {
        let count = items.len() as u64;
        if schema
            .get("minItems")
            .and_then(Value::as_u64)
            .is_some_and(|min| count < min)
        {
            problems.push(format!("{place} needs more items."));
        }
        if schema
            .get("maxItems")
            .and_then(Value::as_u64)
            .is_some_and(|max| count > max)
        {
            problems.push(format!("{place} has too many items."));
        }
        if let Some(item) = schema.get("items").filter(|item| item.is_object()) {
            for (index, one) in items.iter().enumerate() {
                check(item, one, &format!("{place}[{index}]"), problems);
            }
        }
    }
    if let Value::Object(fields) = value {
        let properties = schema.get("properties").and_then(Value::as_object);
        for name in schema
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if fields.get(name).is_none_or(Value::is_null) {
                problems.push(format!("{} is missing.", named(at, name)));
            }
        }
        for (name, field) in fields {
            match properties.and_then(|properties| properties.get(name)) {
                Some(own) => check(own, field, &named(at, name), problems),
                None if schema.get("additionalProperties") == Some(&Value::Bool(false)) => problems
                    .push(format!(
                        "{} isn't something this tool takes.",
                        named(at, name)
                    )),
                None => {}
            }
        }
    }
}

pub fn problems(schema: &Value, input: &Value) -> Vec<String> {
    let mut found = Vec::new();
    check(schema, input, "", &mut found);
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_fitting_input_has_no_problems() {
        let schema = json!({
            "type": "object",
            "properties": { "track": { "type": "string", "enum": ["Kick", "Snare"] }, "step": { "type": "integer", "minimum": 1, "maximum": 16 } },
            "required": ["track", "step"],
            "additionalProperties": false
        });
        assert!(problems(&schema, &json!({ "track": "Kick", "step": 5 })).is_empty());
    }

    #[test]
    fn each_problem_says_what_to_fix() {
        let schema = json!({
            "type": "object",
            "properties": { "track": { "type": "string", "enum": ["Kick", "Snare"] }, "step": { "type": "integer", "maximum": 16 } },
            "required": ["track", "step"],
            "additionalProperties": false
        });
        let found = problems(
            &schema,
            &json!({ "track": "Hat", "step": 20, "loud": true }),
        );
        assert!(found
            .iter()
            .any(|text| text.starts_with("track should be one of")));
        assert!(found
            .iter()
            .any(|text| text == "step should be at most 16."));
        assert!(found
            .iter()
            .any(|text| text == "loud isn't something this tool takes."));
        assert_eq!(
            problems(&schema, &json!({ "track": "Kick" })),
            vec!["step is missing.".to_owned()]
        );
    }
}
