//! Port of T3 Code gitHubIssueTemplates.ts (MIT © 2026 T3 Tools Inc.).
//! Repository forms become an editable Markdown draft. A form cannot request
//! file access, inject a link into native chrome or trigger an upload.
use super::{merge, Template, Value, INCOMPLETE};
use serde::Deserialize;

const CONFIG: &str = "The GitHub issue template configuration is unreadable.";

#[derive(Deserialize, Default)]
struct Config {
    blank_issues_enabled: Option<bool>,
}

#[derive(Deserialize)]
struct Form {
    name: String,
    description: String,
    title: Option<String>,
    labels: Option<Names>,
    assignees: Option<Names>,
    body: Vec<Field>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Scalar {
    Text(String),
    Bool(bool),
    Number(serde_json::Number),
}

impl Scalar {
    fn text(self) -> String {
        match self {
            Self::Text(v) => v,
            Self::Bool(v) => v.to_string(),
            Self::Number(v) => v.to_string(),
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Names {
    One(Scalar),
    Many(Vec<Scalar>),
}
fn names(value: Option<Names>) -> Vec<String> {
    let raw = match value {
        Some(Names::One(v)) => v.text().split(',').map(str::to_owned).collect::<Vec<_>>(),
        Some(Names::Many(v)) => v.into_iter().map(Scalar::text).collect(),
        None => return vec![],
    };
    raw.iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

#[derive(Deserialize)]
struct Field {
    #[serde(rename = "type")]
    kind: String,
    id: Option<String>,
    attributes: Option<Attributes>,
    validations: Option<Validation>,
}

#[derive(Default, Deserialize)]
struct Attributes {
    label: Option<String>,
    description: Option<String>,
    value: Option<String>,
    placeholder: Option<String>,
    render: Option<String>,
    multiple: Option<bool>,
    default: Option<Defaults>,
    options: Option<Vec<Choice>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Defaults {
    One(i64),
    Many(Vec<i64>),
}
impl Defaults {
    fn contains(&self, index: i64) -> bool {
        match self {
            Self::One(v) => *v == index,
            Self::Many(values) => values.contains(&index),
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Choice {
    Plain(Scalar),
    Named {
        label: String,
        required: Option<bool>,
    },
}

#[derive(Deserialize, Default)]
struct Validation {
    required: Option<bool>,
    accept: Option<String>,
}

impl Field {
    fn markdown(self) -> String {
        let attr = self.attributes.unwrap_or_default();
        let validation = self.validations.unwrap_or_default();
        if self.kind == "markdown" {
            return attr.value.unwrap_or_default();
        }
        let label = attr.label.or(self.id).unwrap_or_else(|| self.kind.clone());
        let mut rows = vec![format!("### {label}")];
        if let Some(v) = attr.description {
            rows.push(v);
        }
        if validation.required == Some(true) {
            rows.push("Required.".into());
        }
        if let Some(v) = attr.placeholder.filter(|s| !s.is_empty()) {
            rows.push(format!("Example:\n> {}", v.trim().replace('\n', "\n> ")));
        }
        if let Some(v) = attr.render.filter(|s| !s.is_empty()) {
            rows.push(format!("Format: {v}"));
        }
        if let Some(v) = validation.accept.filter(|s| !s.is_empty()) {
            rows.push(format!("Accepted files: {v}"));
        }
        if matches!(self.kind.as_str(), "checkboxes" | "dropdown") {
            let dropdown = self.kind == "dropdown";
            if dropdown {
                rows.push(
                    if attr.multiple == Some(true) {
                        "Choose one or more:"
                    } else {
                        "Choose one:"
                    }
                    .into(),
                );
            }
            let choices = attr
                .options
                .unwrap_or_default()
                .into_iter()
                .enumerate()
                .map(|(i, choice)| {
                    let (label, required) = match choice {
                        Choice::Plain(label) => (label.text(), false),
                        Choice::Named { label, required } => (label, required == Some(true)),
                    };
                    if dropdown {
                        let mark = if attr.default.as_ref().is_some_and(|d| d.contains(i as i64)) {
                            " (default)"
                        } else {
                            ""
                        };
                        format!("- {label}{mark}")
                    } else {
                        let mark = if required { " (required)" } else { "" };
                        format!("- [ ] {label}{mark}")
                    }
                })
                .collect::<Vec<_>>();
            rows.push(choices.join("\n"));
        }
        if let Some(v) = attr.value {
            rows.push(v);
        }
        rows.into_iter()
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

impl Form {
    fn into_template(self, key: &str) -> Template {
        Template {
            key: key.into(),
            name: self.name.trim().into(),
            about: self.description,
            title: self.title.unwrap_or_default(),
            labels: names(self.labels),
            assignees: names(self.assignees),
            body: self
                .body
                .into_iter()
                .map(Field::markdown)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n"),
        }
    }
}

// Bound the work before parsing untrusted YAML. Aliases are outside the
// supported issue form schema and can otherwise expand a small blob repeatedly.
fn permits_yaml(raw: &str) -> bool {
    if raw.len() > 65536 {
        return false;
    }
    let anchor = raw
        .split(|c: char| c.is_whitespace() || "[{,".contains(c))
        .any(|word| word.starts_with('&') && word.len() > 1);
    !anchor || !raw.contains('*')
}

pub(super) fn append(directory: &Value, list: &mut Vec<Template>) -> Result<bool, &'static str> {
    if directory.is_null() {
        return Ok(true);
    }
    if directory["__typename"] != "Tree" {
        return Err(INCOMPLETE);
    }
    let mut enabled = None;
    let mut total = 0usize;
    for entry in directory["entries"].as_array().ok_or(INCOMPLETE)? {
        let key = super::text(&entry["name"])?;
        let lower = key.to_ascii_lowercase();
        if !lower.ends_with(".yaml") && !lower.ends_with(".yml") {
            continue;
        }
        let blob = &entry["object"];
        if blob["__typename"] != "Blob" || blob["isTruncated"] != false {
            return Err(INCOMPLETE);
        }
        let raw = blob["text"].as_str().ok_or(INCOMPLETE)?;
        total += raw.len();
        if total > 1024 * 1024 {
            return Err(INCOMPLETE);
        }
        if matches!(lower.as_str(), "config.yml" | "config.yaml") {
            if enabled.is_some() || !permits_yaml(raw) {
                return Err(CONFIG);
            }
            let config = serde_yaml::from_str::<Option<Config>>(raw)
                .map_err(|_| CONFIG)?
                .unwrap_or_default();
            enabled = Some(config.blank_issues_enabled.unwrap_or(true));
        } else if permits_yaml(raw) {
            // An invalid individual form does not invalidate other templates.
            let Ok(form) = serde_yaml::from_str::<Form>(raw) else {
                continue;
            };
            if form.name.trim().is_empty() || form.body.len() > 256 {
                continue;
            }
            merge(list, form.into_template(key))?;
        }
    }
    Ok(enabled.unwrap_or(true))
}
