//! Questions an agent asks with a form. Each field becomes a question, and the answers go back as the form names them.

use std::collections::HashMap;

use serde_json::{json, Map, Value};

use crate::engine::items::{Question, QuestionOption};
use crate::engine::text;

/// The field next to a list of choices that takes an answer of the person's own.
const OWN_FIELDS: [&str; 3] = ["__other", "_other", "_custom"];
const OWN_ANSWERS: [&str; 2] = ["Type your own answer", "Add your own answer"];

/// Which part of a field holds the question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asks {
    /// The description, under the title.
    Plain,
    /// The title, when there is no description.
    Title,
    /// The title, under the description.
    TitleUnderDescription,
}

struct Choice {
    value: Value,
    label: String,
    about: Option<String>,
}

fn told<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value[key]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn plain(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

fn choices(holder: &Value) -> Vec<Choice> {
    let titled = ["oneOf", "anyOf"]
        .iter()
        .find_map(|list| holder[*list].as_array());
    if let Some(list) = titled {
        return list
            .iter()
            .filter(|choice| !choice["const"].is_null())
            .map(|choice| Choice {
                value: choice["const"].clone(),
                label: told(choice, "title").map_or_else(|| plain(&choice["const"]), str::to_owned),
                about: told(choice, "description").map(str::to_owned),
            })
            .collect();
    }
    holder["enum"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(at, value)| Choice {
            value: value.clone(),
            label: holder["enumNames"][at]
                .as_str()
                .map_or_else(|| plain(value), str::to_owned),
            about: None,
        })
        .collect()
}

pub fn labelled(labels: Vec<String>) -> Vec<QuestionOption> {
    let option = |label| QuestionOption {
        id: None,
        label,
        description: None,
        preview: None,
    };
    labels.into_iter().map(option).collect()
}

/// Options an agent gives with a label and what it means.
pub fn described(options: &Value) -> Vec<QuestionOption> {
    let option = |option: &Value| {
        Some(QuestionOption {
            id: None,
            label: option["label"].as_str()?.to_owned(),
            description: text(option, "description").map(str::to_owned),
            preview: None,
        })
    };
    let options = options.as_array().into_iter().flatten();
    options.filter_map(option).collect()
}

/// Texts that are the same get a number, because an answer names its question and its choice by their text.
pub fn distinct(texts: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (at, text) in texts.iter().enumerate() {
        let mut told = text.clone();
        if texts.iter().filter(|other| *other == text).count() > 1 {
            let mut number = at + 1;
            told = format!("{text} ({number})");
            while out.contains(&told) || texts.contains(&told) {
                number += 1;
                told = format!("{text} ({number})");
            }
        }
        out.push(told);
    }
    out
}

fn own_field(properties: &Map<String, Value>, key: &str) -> Option<String> {
    OWN_FIELDS
        .iter()
        .map(|end| format!("{key}{end}"))
        .find(|name| {
            properties.get(name).is_some_and(|field| {
                field["type"].as_str().is_none_or(|kind| kind == "string")
                    && choices(field).is_empty()
                    && (!name.ends_with("_custom")
                        || told(field, "description").is_some_and(|own| OWN_ANSWERS.contains(&own)))
            })
        })
}

fn last_number(key: &str) -> Option<u64> {
    key.rsplit(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

fn limits(min: u64, max: Option<u64>, count: u64) -> Option<String> {
    let max = max.filter(|max| *max < count);
    match (min > 1, max) {
        (true, Some(max)) if max == min => Some(format!("Pick {min}.")),
        (true, Some(max)) => Some(format!("Pick {min} to {max}.")),
        (true, None) => Some(format!("Pick at least {min}.")),
        (false, Some(max)) => Some(format!("Pick up to {max}.")),
        (false, None) => None,
    }
}

/// One field without its question, or nothing if Misty can't ask for it.
fn field(key: &str, field: &Value, own: Option<&String>, required: bool) -> Option<Value> {
    let multi = field["type"] == "array";
    let mut choices = choices(if multi { &field["items"] } else { field });
    let kind = match field["type"].as_str() {
        Some("array") if choices.is_empty() => return None,
        Some("array") => "multi",
        Some("boolean") => {
            choices = [("Yes", true), ("No", false)]
                .into_iter()
                .map(|(label, value)| Choice {
                    value: json!(value),
                    label: label.to_owned(),
                    about: None,
                })
                .collect();
            "choice"
        }
        None | Some("string" | "number" | "integer") if !choices.is_empty() => "choice",
        Some("string") => "text",
        Some("number") => "number",
        Some("integer") => "integer",
        _ => return None,
    };
    let other = own.is_some() && choices.iter().any(|choice| choice.value == "other");
    if other {
        choices.retain(|choice| choice.value != "other");
    }
    let (min, max) = if multi {
        (&field["minItems"], &field["maxItems"])
    } else {
        (&field["minimum"], &field["maximum"])
    };
    if multi {
        let (min, max) = (min.as_u64().unwrap_or(0), max.as_u64());
        let count = u64::try_from(choices.len()).unwrap_or(u64::MAX);
        if max.is_some_and(|max| max == 0 || min > max) || (min > count && own.is_none()) {
            return None;
        }
    }
    let labels: Vec<String> = choices.iter().map(|choice| choice.label.clone()).collect();
    let options: Vec<Value> = distinct(&labels)
        .into_iter()
        .zip(&choices)
        .map(|(label, choice)| json!({ "label": label, "description": choice.about }))
        .collect();
    let values: Vec<&Value> = choices.iter().map(|choice| &choice.value).collect();
    Some(json!({
        "key": key,
        "kind": kind,
        "required": required,
        "multiSelect": multi,
        "options": options,
        "values": values,
        "min": min,
        "max": max,
        "other": own,
        "otherValue": other.then_some("other"),
    }))
}

/// The fields of a form, or nothing if Misty can't show all of it.
pub fn fields(params: &Value, asks: Asks) -> Option<Vec<Value>> {
    if params["mode"] != "form" {
        return None;
    }
    let schema = &params["requestedSchema"];
    let properties = schema["properties"].as_object()?;
    let required = |key: &str| {
        schema["required"]
            .as_array()
            .is_some_and(|keys| keys.iter().any(|name| name.as_str() == Some(key)))
    };
    let own: HashMap<&str, String> = properties
        .iter()
        .filter(|(_, field)| {
            let multi = field["type"] == "array";
            !choices(if multi { &field["items"] } else { field }).is_empty()
        })
        .filter_map(|(key, _)| Some((key.as_str(), own_field(properties, key)?)))
        .filter(|(_, own)| !required(own))
        .collect();
    let mut keys: Vec<&String> = properties
        .keys()
        .filter(|key| !own.values().any(|own| own == *key))
        .collect();
    if keys.iter().all(|key| last_number(key).is_some()) {
        keys.sort_by_key(|key| last_number(key));
    }
    let message = told(params, "message");
    let only = keys.len() == 1;
    let mut fields = Vec::new();
    let mut asked = Vec::new();
    for (at, key) in keys.into_iter().enumerate() {
        let given = &properties[key];
        let number = format!("Question {}", at + 1);
        let (title, about) = (told(given, "title"), told(given, "description"));
        let (header, mut question) = match (asks, title, about) {
            (Asks::TitleUnderDescription, Some(title), about) => {
                (about.map_or(number, str::to_owned), title.to_owned())
            }
            (Asks::Title, Some(title), None) => (number, title.to_owned()),
            (_, title, Some(about)) => (title.map_or(number, str::to_owned), about.to_owned()),
            (_, title, None) if only => (
                title.map_or(number, str::to_owned),
                message.or(title).unwrap_or(key).to_owned(),
            ),
            (_, title, None) => {
                let title = title.unwrap_or(key);
                let first = message.filter(|_| at == 0);
                (
                    number,
                    first.map_or_else(
                        || title.to_owned(),
                        |message| format!("{message}\n\n{title}"),
                    ),
                )
            }
        };
        let mut field = field(key, given, own.get(key.as_str()), required(key))?;
        if field["multiSelect"] == true {
            let count = field["options"].as_array().map_or(0, Vec::len);
            let told = limits(
                field["min"].as_u64().unwrap_or(0),
                field["max"].as_u64(),
                u64::try_from(count).unwrap_or(u64::MAX),
            );
            if let Some(told) = told {
                question = format!("{question} {told}");
            }
        }
        field["header"] = json!(header);
        asked.push(question);
        fields.push(field);
    }
    for (field, question) in fields.iter_mut().zip(distinct(&asked)) {
        field["question"] = json!(question);
    }
    (!fields.is_empty()).then_some(fields)
}

/// Lets the person write an answer of their own to every list of choices, for agents that take one in its place.
pub fn with_own_answers(mut fields: Vec<Value>) -> Vec<Value> {
    for field in &mut fields {
        let words = field["values"]
            .as_array()
            .is_some_and(|values| !values.is_empty() && values.iter().all(Value::is_string));
        field["own"] = json!(words);
    }
    fields
}

pub fn questions(fields: &[Value]) -> Vec<Question> {
    fields
        .iter()
        .map(|field| Question {
            id: plain(&field["key"]),
            header: field["header"].as_str().map(str::to_owned),
            question: plain(&field["question"]),
            options: described(&field["options"]),
            multiple: field["multiSelect"] == true,
            free_text: field["other"].is_string()
                || field["own"] == true
                || field["options"].as_array().is_none_or(Vec::is_empty),
        })
        .collect()
}

fn number(field: &Value, own: &str) -> Option<Value> {
    let own = own.trim();
    let (value, size) = if field["kind"] == "integer" {
        let whole: i64 = own.parse().ok()?;
        #[allow(clippy::cast_precision_loss, reason = "only compared with a limit")]
        let size = whole as f64;
        (json!(whole), size)
    } else {
        let size: f64 = own.parse().ok().filter(|size: &f64| size.is_finite())?;
        (json!(size), size)
    };
    let fits = field["min"].as_f64().is_none_or(|min| size >= min)
        && field["max"].as_f64().is_none_or(|max| size <= max);
    fits.then_some(value)
}

/// The reply to a form. Without an answer that the form requires, the whole form is cancelled.
pub fn form_answer(fields: &Value, answers: Option<&Value>) -> Result<Value, &'static str> {
    let cancelled = json!({ "action": "cancel" });
    let Some(answers) = answers else {
        return Ok(cancelled);
    };
    let answers = answers
        .as_object()
        .ok_or("the answers must be keyed by the question")?;
    let mut content = Map::new();
    for field in fields.as_array().ok_or("the form is missing")? {
        let key = field["key"].as_str().ok_or("a field has no name")?;
        let given: Option<Vec<&str>> =
            match answers.get(field["question"].as_str().unwrap_or_default()) {
                None | Some(Value::Null) => None,
                Some(Value::String(text)) => Some(vec![text.as_str()]),
                Some(Value::Array(list)) => Some(list.iter().filter_map(Value::as_str).collect()),
                Some(_) => return Err("an answer must be a label or a list of labels"),
            };
        let options = field["options"].as_array().map_or(&[][..], Vec::as_slice);
        let mut picked: Vec<Value> = Vec::new();
        let mut own: Vec<&str> = Vec::new();
        for text in given.iter().flatten().copied() {
            match options.iter().position(|option| option["label"] == text) {
                Some(at) if picked.contains(&field["values"][at]) => {}
                Some(at) => picked.push(field["values"][at].clone()),
                None if text.trim().is_empty() => {}
                None => own.push(text),
            }
        }
        let other = field["other"].as_str();
        let written = field["own"] == true && other.is_none();
        if !own.is_empty() && !options.is_empty() && other.is_none() && !written {
            return Err("This question only takes one of its options");
        }
        if written && !options.is_empty() {
            picked.extend(own.drain(..).map(|own| json!(own.trim())));
        }
        let own = Some(own.join("; ")).filter(|own| !own.is_empty());
        let mut taken = own.is_some() && other.is_some();
        let value = match field["kind"].as_str() {
            _ if field["multiSelect"] == true => {
                let count = u64::try_from(picked.len()).unwrap_or(u64::MAX) + u64::from(taken);
                let fits = field["min"].as_u64().is_none_or(|min| count >= min)
                    && field["max"].as_u64().is_none_or(|max| count <= max);
                taken &= fits;
                (fits && given.is_some() && !(picked.is_empty() && taken))
                    .then_some(Value::Array(picked))
            }
            Some("number" | "integer") => own.as_deref().and_then(|own| number(field, own)),
            _ if options.is_empty() => own.as_deref().map(|own| json!(own)),
            _ => picked
                .into_iter()
                .next()
                .or_else(|| Some(field["otherValue"].clone()).filter(|v| taken && !v.is_null())),
        };
        if field["required"] == true && value.is_none() && !taken {
            return Ok(cancelled);
        }
        if let Some(value) = value {
            content.insert(key.to_owned(), value);
        }
        if let (true, Some(other), Some(own)) = (taken, other, own) {
            content.insert(other.to_owned(), json!(own));
        }
    }
    Ok(json!({ "action": "accept", "content": content }))
}
