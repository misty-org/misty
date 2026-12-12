// Adapted from T3 Code (MIT, Copyright (c) 2026 T3 Tools Inc.), packages/provider-testing/src/replayTranscript.ts and packages/effect-codex-app-server/src/replay.ts. Changed by Misty.
use std::collections::HashMap;
use std::fmt;

use serde_json::{Map, Value};

pub const ANY: &str = "<any>";
pub const ANY_STRING: &str = "<string>";
pub const ANY_NUMBER: &str = "<number>";
pub const ANY_UUID: &str = "<uuid>";
pub const PARTIAL_KEY: &str = "$partial";
const CAPTURE: &str = "<capture:";
const REFERENCE: &str = "<ref:";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Placeholders {
    pairs: Vec<(String, String)>,
}

impl Placeholders {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, placeholder: &str, real: impl Into<String>) -> Self {
        let real = real.into();
        if !real.is_empty() {
            self.pairs.push((placeholder.to_owned(), real));
            self.pairs
                .sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
        }
        self
    }

    pub fn fill(&self, text: &str) -> String {
        let mut out = text.to_owned();
        for (placeholder, real) in &self.pairs {
            if out.contains(placeholder.as_str()) {
                out = out.replace(placeholder.as_str(), real);
            }
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mismatch {
    pub path: String,
    pub expected: String,
    pub actual: String,
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "at {}: expected {}, got {}",
            if self.path.is_empty() {
                "$"
            } else {
                &self.path
            },
            self.expected,
            self.actual
        )
    }
}

#[derive(Clone, Debug, Default)]
pub struct Matcher {
    placeholders: Placeholders,
    captures: HashMap<String, Value>,
}

fn token<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.strip_prefix(prefix)?.strip_suffix('>')
}

pub fn is_uuid(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(part, len)| part.len() == len && part.chars().all(|c| c.is_ascii_hexdigit()))
}

impl Matcher {
    pub fn new(placeholders: Placeholders) -> Self {
        Self {
            placeholders,
            captures: HashMap::new(),
        }
    }

    pub fn captured(&self, name: &str) -> Option<&Value> {
        self.captures.get(name)
    }

    pub fn check(&mut self, expected: &Value, actual: &Value) -> Result<(), Mismatch> {
        let mut captures = self.captures.clone();
        self.walk(expected, actual, "", &mut captures)?;
        self.captures = captures;
        Ok(())
    }

    pub fn materialize(&self, frame: &Value) -> Value {
        match frame {
            Value::String(text) => match token(text, REFERENCE) {
                Some(name) => self
                    .captures
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| Value::String(text.clone())),
                None => Value::String(self.placeholders.fill(text)),
            },
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| self.materialize(v)).collect())
            }
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, value)| (key.clone(), self.materialize(value)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    fn walk(
        &self,
        expected: &Value,
        actual: &Value,
        path: &str,
        captures: &mut HashMap<String, Value>,
    ) -> Result<(), Mismatch> {
        let fail = || Mismatch {
            path: path.to_owned(),
            expected: expected.to_string(),
            actual: actual.to_string(),
        };
        match expected {
            Value::String(text) => {
                if text == ANY {
                    return Ok(());
                }
                if text == ANY_STRING {
                    return actual.is_string().then_some(()).ok_or_else(fail);
                }
                if text == ANY_NUMBER {
                    return actual.is_number().then_some(()).ok_or_else(fail);
                }
                if text == ANY_UUID {
                    return actual
                        .as_str()
                        .is_some_and(is_uuid)
                        .then_some(())
                        .ok_or_else(fail);
                }
                if let Some(name) = token(text, CAPTURE) {
                    if let Some(kept) = captures.get(name) {
                        return (kept == actual).then_some(()).ok_or_else(fail);
                    }
                    captures.insert(name.to_owned(), actual.clone());
                    return Ok(());
                }
                if let Some(name) = token(text, REFERENCE) {
                    return (captures.get(name) == Some(actual))
                        .then_some(())
                        .ok_or_else(fail);
                }
                let filled = self.placeholders.fill(text);
                (actual.as_str() == Some(filled.as_str()))
                    .then_some(())
                    .ok_or_else(fail)
            }
            Value::Array(expected_items) => {
                let actual_items = actual.as_array().ok_or_else(fail)?;
                if expected_items.len() != actual_items.len() {
                    return Err(fail());
                }
                for (at, (e, a)) in expected_items.iter().zip(actual_items).enumerate() {
                    self.walk(e, a, &format!("{path}[{at}]"), captures)?;
                }
                Ok(())
            }
            Value::Object(expected_map) => {
                let actual_map = actual.as_object().ok_or_else(fail)?;
                self.walk_object(expected_map, actual_map, path, captures)
            }
            other => (other == actual).then_some(()).ok_or_else(fail),
        }
    }

    fn walk_object(
        &self,
        expected: &Map<String, Value>,
        actual: &Map<String, Value>,
        path: &str,
        captures: &mut HashMap<String, Value>,
    ) -> Result<(), Mismatch> {
        let partial = expected.get(PARTIAL_KEY) == Some(&Value::Bool(true));
        for (key, value) in expected {
            if key == PARTIAL_KEY {
                continue;
            }
            let child = format!("{path}.{key}");
            let Some(actual_value) = actual.get(key) else {
                return Err(Mismatch {
                    path: child,
                    expected: value.to_string(),
                    actual: "nothing".into(),
                });
            };
            self.walk(value, actual_value, &child, captures)?;
        }
        if !partial {
            if let Some(extra) = actual.keys().find(|key| !expected.contains_key(*key)) {
                return Err(Mismatch {
                    path: format!("{path}.{extra}"),
                    expected: "nothing".into(),
                    actual: actual[extra].to_string(),
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "matcher_tests.rs"]
mod tests;
