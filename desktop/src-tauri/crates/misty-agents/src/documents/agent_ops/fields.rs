//! Reading one step: which one it is, and its fields with their types.

use std::cell::RefCell;
use std::collections::BTreeSet;

use crate::tools::office_ops::{office_ops, OfficeOp};
use serde_json::{Map, Value};

/// Why a step can't be done.
pub(super) enum Wrong {
    /// It isn't written the way it should be, so what it takes is said with it.
    Shape(String),
    /// It is, but not in this file.
    Failed(String),
}

impl From<String> for Wrong {
    fn from(why: String) -> Self {
        Self::Failed(why)
    }
}

pub(super) enum Step<'a> {
    Op(Op<'a>),
    /// An action of the engine, in its own form.
    Raw {
        action: &'a str,
        payload: Value,
    },
}

/// A step in an agent's words. It keeps count of the fields that were read, so that one it doesn't take is an error
/// instead of being left out without a word.
pub(super) struct Op<'a> {
    spec: &'static OfficeOp,
    /// The field its name came in.
    named_by: &'static str,
    fields: &'a Map<String, Value>,
    read: RefCell<BTreeSet<String>>,
}

fn known(domain: &str, name: &str) -> Option<&'static OfficeOp> {
    office_ops(domain)?
        .iter()
        .find(|op| op.name == name || op.aliases.contains(&name))
}

/// Slides call their own actions by `type`, and these names are both. They are the engine's unless they carry a field
/// that only an agent's words have.
fn is_engine_slide_action(name: &str, fields: &Map<String, Value>) -> bool {
    let is_text = |key: &str| fields.get(key).is_some_and(Value::is_string);
    match name {
        "insert_picture" => fields.contains_key("dataBase64"),
        "apply_theme" => !is_text("theme"),
        "set_notes" => !fields.contains_key("notes"),
        "set_transition" => !is_text("kind") && !fields.contains_key("allSlides"),
        _ => false,
    }
}

pub(super) fn read_step<'a>(domain: &'static str, value: &'a Value) -> Result<Step<'a>, String> {
    let names = || {
        let names: Vec<&str> = office_ops(domain)
            .unwrap_or_default()
            .iter()
            .map(|op| op.name)
            .collect();
        names.join(", ")
    };
    let Some(fields) = value.as_object() else {
        return Err(format!(
            "has to be an object with `op`, one of: {}.",
            names()
        ));
    };
    let word = |key: &str| fields.get(key).and_then(Value::as_str).map(str::trim);

    let raw_key = if domain == "slides" { "type" } else { "action" };
    if domain != "slides" && word("op").is_none() && fields.contains_key("payload") {
        if let Some(action) = word(raw_key) {
            return Ok(Step::Raw {
                action,
                payload: fields["payload"].clone(),
            });
        }
    }
    for named_by in ["op", "type", "action"] {
        let Some(name) = word(named_by) else { continue };
        let Some(spec) = known(domain, name) else {
            continue;
        };
        if domain == "slides" && named_by == "type" && is_engine_slide_action(name, fields) {
            break;
        }
        return Ok(Step::Op(Op {
            spec,
            named_by,
            fields,
            read: RefCell::default(),
        }));
    }
    match (word("op"), word(raw_key)) {
        (None, Some(action)) if domain == "slides" => Ok(Step::Raw {
            action,
            payload: value.clone(),
        }),
        (None, Some(action)) if fields.len() == 1 => Ok(Step::Raw {
            action,
            payload: Value::Null,
        }),
        (Some(name), _) | (None, Some(name)) => Err(format!(
            "there is no `{name}`. `op` is one of: {}.",
            names()
        )),
        (None, None) => Err(format!("needs `op`, one of: {}.", names())),
    }
}

/// What a value is, for a sentence about it.
fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "nothing",
        Value::Bool(_) => "true or false",
        Value::Number(_) => "a number",
        Value::String(_) => "text",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

pub(super) fn must_be(key: &str, wanted: &str, value: &Value) -> Wrong {
    Wrong::Shape(format!(
        "`{key}` has to be {wanted}, not {}.",
        kind_of(value)
    ))
}

impl<'a> Op<'a> {
    pub fn name(&self) -> &'static str {
        self.spec.name
    }

    pub fn takes(&self) -> &'static str {
        self.spec.takes
    }

    /// A field, or none if it is missing or null.
    pub fn get(&self, key: &str) -> Option<&'a Value> {
        self.read.borrow_mut().insert(key.to_owned());
        self.fields.get(key).filter(|value| !value.is_null())
    }

    pub fn text(&self, key: &str) -> Result<Option<&'a str>, Wrong> {
        match self.get(key) {
            None => Ok(None),
            Some(Value::String(text)) => Ok(Some(text)),
            Some(other) => Err(must_be(key, "text", other)),
        }
    }

    /// Text that has to be there, though it may be empty.
    pub fn need_text(&self, key: &str) -> Result<&'a str, Wrong> {
        self.text(key)?.ok_or_else(|| self.missing(key))
    }

    /// Text that has to be there with something in it.
    pub fn need_words(&self, key: &str) -> Result<&'a str, Wrong> {
        let text = self.need_text(key)?;
        if text.trim().is_empty() {
            return Err(Wrong::Shape(format!("`{key}` is empty.")));
        }
        Ok(text)
    }

    pub fn missing(&self, key: &str) -> Wrong {
        Wrong::Shape(format!("`{key}` is missing."))
    }

    pub fn flag(&self, key: &str) -> Result<Option<bool>, Wrong> {
        match self.get(key) {
            None => Ok(None),
            Some(Value::Bool(flag)) => Ok(Some(*flag)),
            Some(other) => Err(must_be(key, "true or false", other)),
        }
    }

    pub fn number(&self, key: &str) -> Result<Option<f64>, Wrong> {
        match self.get(key) {
            None => Ok(None),
            Some(value) => match value.as_f64() {
                Some(number) if number.is_finite() => Ok(Some(number)),
                _ => Err(must_be(key, "a number", value)),
            },
        }
    }

    pub fn whole(&self, key: &str) -> Result<Option<u32>, Wrong> {
        match self.get(key) {
            None => Ok(None),
            Some(value) => match whole_number(value) {
                Some(number) => Ok(Some(number)),
                None => Err(must_be(key, "a whole number from 0", value).with(value)),
            },
        }
    }

    pub fn list(&self, key: &str) -> Result<Option<&'a Vec<Value>>, Wrong> {
        match self.get(key) {
            None => Ok(None),
            Some(Value::Array(list)) => Ok(Some(list)),
            Some(other) => Err(must_be(key, "a list", other)),
        }
    }

    pub fn object(&self, key: &str) -> Result<Option<&'a Map<String, Value>>, Wrong> {
        match self.get(key) {
            None => Ok(None),
            Some(Value::Object(fields)) => Ok(Some(fields)),
            Some(other) => Err(must_be(key, "an object", other)),
        }
    }

    /// One of a few words, with its case ignored.
    pub fn choice(
        &self,
        key: &str,
        allowed: &[&'static str],
    ) -> Result<Option<&'static str>, Wrong> {
        self.text(key)?
            .map(|text| one_of(key, text, allowed))
            .transpose()
    }

    /// What a step with several of its own does. It used to be called `op` as well, beside the step's name in `type`.
    pub fn how(&self, allowed: &[&'static str]) -> Result<Option<&'static str>, Wrong> {
        let key = ["action", "op"]
            .into_iter()
            .find(|key| *key != self.named_by && self.fields.contains_key(*key));
        key.map_or(Ok(None), |key| self.choice(key, allowed))
    }

    /// Rows of texts, such as a table's cells. Numbers and true or false are written out.
    pub fn grid(&self, key: &str) -> Result<Option<Vec<Vec<String>>>, Wrong> {
        let Some(rows) = self.list(key)? else {
            return Ok(None);
        };
        let wrong = || {
            Wrong::Shape(format!(
                "`{key}` has to be a list of rows, each a list of texts."
            ))
        };
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let row = row.as_array().ok_or_else(wrong)?;
            let texts: Option<Vec<String>> = row.iter().map(as_words).collect();
            out.push(texts.ok_or_else(wrong)?);
        }
        if out.iter().all(Vec::is_empty) {
            return Err(Wrong::Shape(format!("`{key}` has nothing in it.")));
        }
        Ok(Some(out))
    }

    /// An error if a field was given that this step doesn't take.
    pub fn nothing_left_out(&self) -> Result<(), Wrong> {
        let read = self.read.borrow();
        let extra = self.fields.iter().find(|(key, value)| {
            !value.is_null() && key.as_str() != self.named_by && !read.contains(key.as_str())
        });
        match extra {
            Some((key, _)) => Err(Wrong::Shape(format!("It doesn't take `{key}`."))),
            None => Ok(()),
        }
    }
}

impl Wrong {
    /// Shows the value too, for a number that isn't the right one.
    fn with(self, value: &Value) -> Self {
        match (self, value) {
            (Self::Shape(why), Value::Number(number)) => {
                Self::Shape(why.replace("not a number", &format!("not {number}")))
            }
            (other, _) => other,
        }
    }
}

/// A whole number from 0, also when it is written 2.0.
pub(super) fn whole_number(value: &Value) -> Option<u32> {
    let number = value.as_f64()?;
    let fits = number.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&number);
    fits.then_some(number as u32)
}

/// A single value written out, or none for a list or an object.
pub(super) fn as_words(value: &Value) -> Option<String> {
    match value {
        Value::Null => Some(String::new()),
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Array(_) | Value::Object(_) => None,
    }
}

pub(super) fn one_of(
    key: &str,
    text: &str,
    allowed: &[&'static str],
) -> Result<&'static str, Wrong> {
    allowed
        .iter()
        .find(|word| word.eq_ignore_ascii_case(text.trim()))
        .copied()
        .ok_or_else(|| {
            Wrong::Shape(format!(
                "`{key}` can't be `{text}`. It is one of: {}.",
                allowed.join(", ")
            ))
        })
}

/// A color as RRGGBB, with or without its #.
pub(super) fn color(key: &str, text: &str) -> Result<String, Wrong> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Ok(hex.to_ascii_uppercase());
    }
    Err(Wrong::Shape(format!(
        "`{key}` has to be a color like 1F4E79, not `{text}`."
    )))
}

/// A picture's bytes, from base64 or a data: address.
pub(super) fn picture(op: &Op) -> Result<Vec<u8>, Wrong> {
    use base64::Engine as _;
    let text = op.need_words("base64")?;
    let text = match text.split_once(";base64,") {
        Some((start, rest)) if start.starts_with("data:") => rest,
        _ => text,
    };
    let text: String = text.split_whitespace().collect();
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .map_err(|_| Wrong::Shape("`base64` isn't base64.".to_owned()))
}

/// A picture's type, and its size in pixels where its first bytes say so.
pub(super) fn picture_kind(bytes: &[u8]) -> Option<(&'static str, Option<(f64, f64)>)> {
    let big = |at: usize| {
        let four = bytes.get(at..at + 4)?;
        Some(f64::from(u32::from_be_bytes(four.try_into().ok()?)))
    };
    let small = |at: usize| {
        let two = bytes.get(at..at + 2)?;
        Some(f64::from(u16::from_le_bytes(two.try_into().ok()?)))
    };
    let both =
        |w: Option<f64>, h: Option<f64>| Some((w?, h?)).filter(|(w, h)| *w > 0.0 && *h > 0.0);
    Some(match bytes {
        [0x89, b'P', b'N', b'G', ..] => ("image/png", both(big(16), big(20))),
        [0xFF, 0xD8, 0xFF, ..] => ("image/jpeg", jpeg_size(bytes)),
        [b'G', b'I', b'F', b'8', ..] => ("image/gif", both(small(6), small(8))),
        [b'B', b'M', ..] => ("image/bmp", both(small(18), small(22))),
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => ("image/tiff", None),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => ("image/webp", None),
        _ => return None,
    })
}

/// A JPEG says its size in the frame that comes after its other headers.
fn jpeg_size(bytes: &[u8]) -> Option<(f64, f64)> {
    let mut at = 2;
    loop {
        let [0xFF, marker, high, low] = *bytes.get(at..at + 4)? else {
            return None;
        };
        if matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            let [h1, h2, w1, w2] = *bytes.get(at + 5..at + 9)? else {
                return None;
            };
            let (w, h) = (u16::from_be_bytes([w1, w2]), u16::from_be_bytes([h1, h2]));
            return (w > 0 && h > 0).then_some((f64::from(w), f64::from(h)));
        }
        at += 2 + usize::from(u16::from_be_bytes([high, low]));
    }
}
