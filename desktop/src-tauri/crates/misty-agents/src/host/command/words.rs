//! Turns the words after `misty` into one of Misty's actions and what it takes.

use serde_json::{json, Map, Value};

use crate::tools::{catalog, input_schema, lookup, ActionSpec};

/// Filled in by Misty when the agent leaves them out.
const FILLED_IN: [&str; 2] = ["spaceId", "tabId"];

const SHORT: &[(&str, &str, &str)] = &[
    ("open", "browser", "open"),
    ("search", "browser", "search"),
    ("read", "browser", "read"),
    ("look", "browser", "snapshot"),
    ("find", "browser", "find"),
    ("click", "browser", "click"),
    ("type", "browser", "type"),
    ("scroll", "browser", "scroll"),
    ("screenshot", "browser", "visual"),
    ("close", "browser", "close"),
    ("go", "app", "navigate"),
    ("notify", "app", "notify"),
    ("tasks", "teams", "task_list"),
    ("spaces", "spaces", "list"),
    ("recall", "memory", "recall"),
    ("remember", "memory", "remember"),
];

pub(super) struct Asked {
    pub spec: &'static ActionSpec,
    pub input: Map<String, Value>,
    pub as_json: bool,
}

fn plain(word: &str) -> String {
    word.chars()
        .filter(|c| *c != '-' && *c != '_')
        .flat_map(char::to_lowercase)
        .collect()
}

fn in_domain(domain: &str, action: &str) -> Option<&'static ActionSpec> {
    let action = plain(action);
    catalog()
        .iter()
        .find(|spec| spec.domain == domain && plain(spec.action) == action)
}

pub(super) fn is_domain(word: &str) -> bool {
    catalog().iter().any(|spec| spec.domain == word)
}

/// The action the first words name, and how many of them did.
pub(super) fn action_of(words: &[String]) -> Result<(&'static ActionSpec, usize), String> {
    let first = words.first().map(String::as_str).unwrap_or_default();
    if let Some(next) = words.get(1) {
        if let Some(spec) = in_domain(first, next) {
            return Ok((spec, 2));
        }
        if first == "task" {
            if let Some(spec) = in_domain("teams", &format!("task{next}")) {
                return Ok((spec, 2));
            }
        }
    }
    if let Some(spec) = first
        .split_once(['.', '_'])
        .and_then(|(domain, action)| in_domain(domain, action))
    {
        return Ok((spec, 1));
    }
    let short = SHORT
        .iter()
        .find(|(word, _, _)| *word == first)
        .and_then(|(_, domain, action)| lookup(domain, action));
    // `misty spaces` lists them, but `misty spaces mesages-read` is a mistake.
    let mistyped = is_domain(first) && words.get(1).is_some_and(|next| !next.starts_with('-'));
    match short {
        Some(spec) if !mistyped => Ok((spec, 1)),
        _ if is_domain(first) => Err(match words.get(1) {
            Some(next) => format!("{first} has no command \"{next}\". Run `misty help {first}`."),
            None => format!("Say what to do with {first}. Run `misty help {first}`."),
        }),
        _ => Err(format!(
            "There is no command \"{first}\". Run `misty help` to see them all."
        )),
    }
}

/// The field a flag means: `--due-on`, `--dueOn` and `--due` are all `dueOn`, and `--space` is `spaceId`.
fn field_of(spec: &ActionSpec, flag: &str) -> Option<&'static str> {
    let flag = plain(flag);
    let fields = || spec.allowed_fields.iter().copied();
    fields().find(|field| plain(field) == flag).or_else(|| {
        fields().find(|field| {
            field
                .strip_suffix("Ids")
                .is_some_and(|stem| plain(stem) + "s" == flag)
                || ["UserId", "Id", "On"]
                    .iter()
                    .filter_map(|end| field.strip_suffix(end))
                    .any(|stem| plain(stem) == flag)
        })
    })
}

pub(super) fn flag_for(field: &str) -> String {
    let stem = ["UserId", "Id", "On"]
        .iter()
        .find_map(|end| field.strip_suffix(end))
        .filter(|stem| !stem.is_empty())
        .unwrap_or(field);
    let mut flag = String::from("--");
    for letter in stem.chars() {
        if letter.is_ascii_uppercase() {
            flag.push('-');
        }
        flag.extend(letter.to_lowercase());
    }
    flag
}

fn is_kind(schema: &Value, kind: &str) -> bool {
    match &schema["type"] {
        Value::String(one) => one == kind,
        Value::Array(several) => several.iter().any(|one| one == kind),
        _ => false,
    }
}

fn value_of(schema: &Value, field: &str, raw: &str) -> Result<Value, String> {
    let wrong = |what: &str| format!("{} takes {what}, not \"{raw}\".", flag_for(field));
    if is_kind(schema, "string") {
        return Ok(json!(raw));
    }
    if is_kind(schema, "boolean") {
        return match raw {
            "true" | "yes" | "on" => Ok(json!(true)),
            "false" | "no" | "off" => Ok(json!(false)),
            _ => Err(wrong("true or false")),
        };
    }
    if is_kind(schema, "integer") || is_kind(schema, "number") {
        return serde_json::from_str::<Value>(raw)
            .ok()
            .filter(Value::is_number)
            .ok_or_else(|| wrong("a number"));
    }
    if is_kind(schema, "array") && !raw.trim_start().starts_with('[') {
        if !is_kind(&schema["items"], "string") {
            return Err(wrong("a list written as JSON"));
        }
        return Ok(raw
            .split(',')
            .map(str::trim)
            .filter(|one| !one.is_empty())
            .collect());
    }
    if is_kind(schema, "array") || is_kind(schema, "object") {
        return serde_json::from_str(raw).map_err(|_| wrong("JSON"));
    }
    Ok(serde_json::from_str(raw).unwrap_or_else(|_| json!(raw)))
}

/// A path written from where the agent is. Other paths can be relative to something else, so they stay.
fn from_here(field: &str, value: Value, here: &str) -> Value {
    let whole = |path: &str| {
        let near = path == "." || path == ".." || path.starts_with("./") || path.starts_with("../");
        if near && !here.is_empty() {
            std::path::Path::new(here)
                .join(path)
                .components()
                .fold(std::path::PathBuf::new(), |mut whole, part| {
                    match part {
                        std::path::Component::CurDir => {}
                        std::path::Component::ParentDir => {
                            whole.pop();
                        }
                        part => whole.push(part),
                    }
                    whole
                })
                .to_string_lossy()
                .into_owned()
        } else {
            path.to_owned()
        }
    };
    match (field, value) {
        ("path" | "folder" | "cwd", Value::String(path)) => json!(whole(&path)),
        ("paths", Value::Array(paths)) => paths
            .iter()
            .map(|path| {
                path.as_str()
                    .map_or_else(|| path.clone(), |path| json!(whole(path)))
            })
            .collect(),
        (_, value) => value,
    }
}

pub(super) fn read(words: &[String], typed: Option<&str>, here: &str) -> Result<Asked, String> {
    let (spec, used) = action_of(words)?;
    let schema = input_schema(spec);
    let mut input = Map::new();
    let mut loose: Vec<&str> = Vec::new();
    let mut as_json = false;
    let mut rest = words[used..].iter().map(String::as_str).peekable();
    let text = |raw: &str| match (raw, typed) {
        ("-", Some(typed)) => typed.to_owned(),
        _ => raw.to_owned(),
    };
    let mut only_words = false;
    while let Some(word) = rest.next() {
        let flag = word.strip_prefix("--").filter(|_| !only_words);
        let Some(flag) = flag else {
            loose.push(word);
            continue;
        };
        if flag.is_empty() {
            only_words = true;
            continue;
        }
        let (name, joined) = match flag.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (flag, None),
        };
        if name == "json" && field_of(spec, name).is_none() {
            as_json = true;
            continue;
        }
        if name == "args" {
            let raw = text(joined.or_else(|| rest.next()).unwrap_or_default());
            let Ok(Value::Object(given)) = serde_json::from_str(&raw) else {
                return Err("--args takes a JSON object.".to_owned());
            };
            input.extend(given);
            continue;
        }
        let (field, off) = match field_of(spec, name) {
            Some(field) => (field, false),
            None => match name
                .strip_prefix("no-")
                .and_then(|name| field_of(spec, name))
            {
                Some(field) => (field, true),
                None => {
                    return Err(format!("There is no --{name} here.\n{}", usage(spec)));
                }
            },
        };
        let wants = &schema["properties"][field];
        if is_kind(wants, "boolean") && joined.is_none() {
            let said = rest.next_if(|next| matches!(*next, "true" | "false"));
            input.insert(field.to_owned(), json!(!off && said != Some("false")));
            continue;
        }
        let Some(raw) = joined.or_else(|| rest.next()) else {
            return Err(format!("--{name} needs a value."));
        };
        let value = from_here(field, value_of(wants, field, &text(raw))?, here);
        match (input.get_mut(field), value) {
            (Some(Value::Array(kept)), Value::Array(more)) => kept.extend(more),
            (_, value) => {
                input.insert(field.to_owned(), value);
            }
        }
    }

    let open = |input: &Map<String, Value>, all: bool| -> Vec<&'static str> {
        spec.required_fields
            .iter()
            .chain(on_a_page(spec, input))
            .copied()
            .filter(|field| !input.contains_key(*field) && (all || !FILLED_IN.contains(field)))
            .collect()
    };
    let mut places = open(&input, false);
    if loose.len() > places.len() {
        places = open(&input, true);
    }
    if loose.len() > places.len() {
        return Err(format!(
            "That is too many words. Put text with spaces in quotes.\n{}",
            usage(spec)
        ));
    }
    for (field, raw) in places.into_iter().zip(loose) {
        let value = value_of(&schema["properties"][field], field, &text(raw))?;
        input.insert(field.to_owned(), from_here(field, value, here));
    }
    Ok(Asked {
        spec,
        input,
        as_json,
    })
}

pub(super) fn name_of(spec: &ActionSpec) -> String {
    format!("misty {} {}", spec.domain, spec.action.replace('_', "-"))
}

/// What words without a name also fill when a page is clicked or written on: the control first, unless it
/// is named by its label, and then the text.
fn on_a_page(spec: &ActionSpec, input: &Map<String, Value>) -> &'static [&'static str] {
    match (spec.domain, spec.action, input.contains_key("label")) {
        ("browser", "click", false) => &["selector"],
        ("browser", "type", false) => &["selector", "text"],
        ("browser", "type", true) => &["text"],
        _ => &[],
    }
}

pub(super) fn usage(spec: &ActionSpec) -> String {
    let mut line = name_of(spec);
    for field in spec.required_fields {
        if !FILLED_IN.contains(field) {
            line.push_str(&format!(" <{}>", flag_for(field).trim_start_matches('-')));
        }
    }
    for field in spec.allowed_fields {
        if FILLED_IN.contains(field) || !spec.required_fields.contains(field) {
            line.push_str(&format!(" [{}]", flag_for(field)));
        }
    }
    line
}

/// What one command takes, field by field.
pub(super) fn help_for(spec: &ActionSpec) -> String {
    let schema = input_schema(spec);
    let mut text = format!("{}\n{}", usage(spec), spec.summary);
    for field in spec.allowed_fields {
        let about = &schema["properties"][*field];
        let mut line = format!("\n  {}", flag_for(field));
        if let Some(said) = about["description"].as_str() {
            line.push_str(&format!("  {said}"));
        }
        if let Some(values) = about["enum"].as_array() {
            let values: Vec<&str> = values.iter().filter_map(Value::as_str).collect();
            line.push_str(&format!("  ({})", values.join(", ")));
        }
        if is_kind(about, "array") && !is_kind(&about["items"], "string") {
            line.push_str(&format!("  JSON: {}", about["items"]));
        } else if is_kind(about, "object") {
            line.push_str(&format!("  JSON: {}", about["properties"]));
        }
        text.push_str(&line);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(line: &[&str]) -> Result<Asked, String> {
        let words: Vec<String> = line.iter().map(|word| (*word).to_owned()).collect();
        read(&words, Some("typed text"), "/work/app")
    }

    fn input(line: &[&str]) -> (String, Value) {
        let asked = asked(line).unwrap();
        (asked.spec.full_name(), Value::Object(asked.input))
    }

    #[test]
    fn short_and_full_names_mean_the_same_action() {
        let open = ("browser.open".to_owned(), json!({ "url": "example.com" }));
        for line in [
            vec!["open", "example.com"],
            vec!["browser", "open", "example.com"],
            vec!["browser_open", "--url", "example.com"],
            vec!["browser.open", "--url=example.com"],
        ] {
            assert_eq!(input(&line), open);
        }
        assert_eq!(input(&["spaces"]).0, "spaces.list");
        assert!(asked(&["spaces", "nonsense"]).is_err());
        assert!(asked(&["nonsense"]).is_err());
    }

    #[test]
    fn flags_take_the_words_an_agent_would_use() {
        assert_eq!(
            input(&[
                "task",
                "create",
                "Fix it",
                "--team",
                "Web",
                "--due",
                "2027-02-01",
                "--estimate",
                "3",
                "--labels",
                "a,b"
            ]),
            (
                "teams.task_create".to_owned(),
                json!({ "title": "Fix it", "teamId": "Web", "dueOn": "2027-02-01", "estimate": 3, "labelIds": ["a", "b"] })
            )
        );
        assert!(asked(&["open", "a", "b"]).is_err());
        assert!(asked(&["open", "a", "--nonsense", "b"]).is_err());
    }

    #[test]
    fn the_last_places_are_filled_from_words_when_they_are_given() {
        assert_eq!(input(&["close"]).1, json!({}));
        assert_eq!(input(&["close", "tab_1"]).1, json!({ "tabId": "tab_1" }));
    }

    #[test]
    fn a_dash_is_what_was_typed_in() {
        assert_eq!(
            input(&[
                "library",
                "save",
                "--name",
                "a.md",
                "--content",
                "-",
                "--path",
                "./a.md"
            ])
            .1,
            json!({ "name": "a.md", "content": "typed text", "path": "/work/app/a.md" })
        );
    }
}
