//! Orca project-view-field-normalization and project-view-item-normalization.
//! Drops inaccessible and off-repository rows before they reach a Space window.
use super::*;
use std::collections::BTreeMap;
pub(super) fn valid_token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 1024
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-+/=:.".contains(&c))
}
pub(super) fn token(v: &Value) -> Checked<String> {
    v.as_str()
        .filter(|s| valid_token(s))
        .map(String::from)
        .ok_or_else(|| CHANGED.into())
}
pub(super) fn text(v: &Value) -> Checked<String> {
    v.as_str()
        .filter(|s| {
            s.len() <= 4096
                && !s
                    .chars()
                    .any(|c| matches!(c,'\0'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        })
        .map(String::from)
        .ok_or_else(|| CHANGED.into())
}
fn nodes(v: &Value) -> Checked<&Vec<Value>> {
    v["nodes"]
        .as_array()
        .filter(|rows| rows.len() <= 100)
        .ok_or_else(|| CHANGED.into())
}
fn more(v: &Value) -> Checked<bool> {
    v["pageInfo"]["hasNextPage"]
        .as_bool()
        .ok_or_else(|| CHANGED.into())
}

#[derive(Serialize)]
pub(super) struct View {
    pub number: i32,
    name: String,
    #[serde(skip)]
    pub filter: String,
}

#[derive(Serialize)]
pub(super) struct Choice {
    pub id: String,
    name: String,
}
#[derive(Serialize)]
pub(super) struct Field {
    pub id: String,
    name: String,
    pub kind: String,
    pub options: Vec<Choice>,
}
impl Field {
    fn parse(f: &Value) -> Checked<Option<Self>> {
        let kind = f["dataType"].as_str().unwrap_or("");
        let mut options = Vec::new();
        let mut add = |v: &Value, label: &str| -> Checked<()> {
            for choice in v.as_array().filter(|a| a.len() <= 1000).ok_or(CHANGED)? {
                let id = token(&choice["id"])?;
                if options.iter().any(|c: &Choice| c.id == id) {
                    return Err(CHANGED.into());
                }
                options.push(Choice {
                    id,
                    name: text(&choice[label])?,
                });
            }
            Ok(())
        };
        match kind {
            "SINGLE_SELECT" => add(&f["options"], "name")?,
            "ITERATION" => {
                add(&f["configuration"]["iterations"], "title")?;
                add(&f["configuration"]["completedIterations"], "title")?;
            }
            "DATE" | "NUMBER" | "TEXT" => (),
            _ => return Ok(None),
        }
        Ok(Some(Field {
            id: token(&f["id"])?,
            name: text(&f["name"])?,
            kind: kind.into(),
            options,
        }))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ItemRow {
    pub id: String,
    title: String,
    pub url: String,
    number: u64,
    kind: String,
    state: String,
    pub revision: String,
    pub values: BTreeMap<String, String>,
    pub limited: bool,
}

impl Page {
    pub(super) fn parse(reference: &Reference, data: &Value, repo: &str) -> Checked<Self> {
        let project = &data["owner"]["projectV2"];
        if !text(&project["url"])?.eq_ignore_ascii_case(&reference.url) {
            return Err(CHANGED.into());
        }
        token(&data["viewer"]["id"])?;
        token(&project["id"])?;
        let mut views = vec![];
        for view in nodes(&project["views"])? {
            let number = positive(&view["number"].to_string())?;
            if views.iter().any(|v: &View| v.number == number) {
                return Err(CHANGED.into());
            }
            views.push(View {
                number,
                name: text(&view["name"])?,
                filter: if view["filter"].is_null() {
                    String::new()
                } else {
                    text(&view["filter"])?
                },
            });
        }
        if reference
            .view
            .is_some_and(|n| !views.iter().any(|v| v.number == n))
        {
            return Err(
                "GitHub didn’t return that project view. Open the project without a view number."
                    .into(),
            );
        }
        let mut fields = vec![];
        for node in nodes(&project["fields"])? {
            if let Some(field) = Field::parse(node)? {
                if fields.iter().any(|f: &Field| f.id == field.id) {
                    return Err(CHANGED.into());
                }
                fields.push(field);
            }
        }
        Ok(Self {
            title: text(&project["title"])?,
            url: reference.url.clone(),
            viewer: token(&data["viewer"]["login"])?,
            fields,
            views,
            view: reference.view,
            rows: vec![],
            next: None,
            revision: digest(&json!([data, reference.view, repo])),
            limited: more(&project["fields"])? || more(&project["views"])?,
        })
    }

    pub(super) fn fill(&mut self, repo: &str, items: &Value) -> Checked<()> {
        self.next = if more(items)? {
            Some(token(&items["pageInfo"]["endCursor"])?)
        } else {
            None
        };
        for item in nodes(items)? {
            let content = &item["content"];
            let (kind, label) = match content["__typename"].as_str() {
                Some("Issue") => (Kind::Issues, "Issue"),
                Some("PullRequest") => (Kind::Prs, "PR"),
                _ => continue,
            };
            if !repo.eq_ignore_ascii_case(&format!(
                "github.com/{}",
                text(&content["repository"]["nameWithOwner"])?
            )) {
                continue;
            }
            let id = token(&item["id"])?;
            let number = content["number"].as_u64().ok_or(CHANGED)?;
            let url = text(&content["url"])?;
            verify_identity(repo, kind, number, &url)?;
            if self
                .rows
                .iter()
                .any(|r| r.id == id || r.url.eq_ignore_ascii_case(&url))
            {
                return Err(CHANGED.into());
            }
            let fields = &item["fieldValues"];
            let mut values = BTreeMap::new();
            for value in nodes(fields)? {
                let Some(f) = self.fields.iter().find(|f| value["field"]["id"] == f.id) else {
                    continue;
                };
                let raw = match f.kind.as_str() {
                    "SINGLE_SELECT" => token(&value["optionId"])?,
                    "ITERATION" => token(&value["iterationId"])?,
                    "NUMBER" => value["number"].as_number().ok_or(CHANGED)?.to_string(),
                    "DATE" => text(&value["date"])?,
                    "TEXT" => text(&value["text"])?,
                    _ => continue,
                };
                if values.insert(f.id.clone(), raw).is_some() {
                    return Err(CHANGED.into());
                }
            }
            self.rows.push(ItemRow {
                id,
                number,
                url,
                kind: label.into(),
                state: token(
                    &content[if kind == Kind::Prs {
                        "pullRequestState"
                    } else {
                        "state"
                    }],
                )?,
                title: text(&content["title"])?,
                values,
                revision: digest(item),
                limited: more(fields)?,
            });
        }
        Ok(())
    }
}
