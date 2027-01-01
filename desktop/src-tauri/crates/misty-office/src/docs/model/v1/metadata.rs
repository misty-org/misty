use serde::{Deserialize, Serialize};

use crate::docs::model::ModelError;

const MAX_META_TEXT: usize = 4_096;
const MAX_META_TOKEN: usize = 255;
const MAX_META_ITEMS: usize = 4_096;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CoreProperties {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keywords: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_modified_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_printed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

impl CoreProperties {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn validate(&self) -> Result<(), ModelError> {
        for (value, field) in [
            (&self.title, "core.title"),
            (&self.subject, "core.subject"),
            (&self.creator, "core.creator"),
            (&self.keywords, "core.keywords"),
            (&self.description, "core.description"),
            (&self.last_modified_by, "core.lastModifiedBy"),
            (&self.category, "core.category"),
            (&self.content_status, "core.contentStatus"),
        ] {
            check_text(value, MAX_META_TEXT, field)?;
        }
        for (value, field) in [
            (&self.revision, "core.revision"),
            (&self.created, "core.created"),
            (&self.modified, "core.modified"),
            (&self.last_printed, "core.lastPrinted"),
            (&self.language, "core.language"),
            (&self.version, "core.version"),
        ] {
            check_text(value, MAX_META_TOKEN, field)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HeadingPair {
    pub name: String,
    pub count: i32,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppProperties {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub company: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manager: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub characters: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub characters_with_spaces: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paragraphs: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_security: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyperlink_base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_crop: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub links_up_to_date: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_doc: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyperlinks_changed: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub titles_of_parts: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heading_pairs: Vec<HeadingPair>,
}

impl AppProperties {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn validate(&self) -> Result<(), ModelError> {
        for (value, field) in [
            (&self.application, "app.application"),
            (&self.company, "app.company"),
            (&self.manager, "app.manager"),
            (&self.template, "app.template"),
            (&self.hyperlink_base, "app.hyperlinkBase"),
        ] {
            check_text(value, MAX_META_TEXT, field)?;
        }
        check_text(&self.app_version, MAX_META_TOKEN, "app.appVersion")?;
        for (value, field) in [
            (self.total_time, "app.totalTime"),
            (self.pages, "app.pages"),
            (self.words, "app.words"),
            (self.characters, "app.characters"),
            (self.characters_with_spaces, "app.charactersWithSpaces"),
            (self.lines, "app.lines"),
            (self.paragraphs, "app.paragraphs"),
        ] {
            if let Some(value) = value {
                check_domain(value >= 0, field)?;
            }
        }
        if let Some(value) = self.doc_security {
            check_domain(value >= 0, "app.docSecurity")?;
        }
        check_domain(
            self.titles_of_parts.len() <= MAX_META_ITEMS,
            "app.titlesOfParts",
        )?;
        for title in &self.titles_of_parts {
            check_domain(title.len() <= MAX_META_TEXT, "app.titlesOfParts")?;
        }
        check_domain(
            self.heading_pairs.len() <= MAX_META_ITEMS,
            "app.headingPairs",
        )?;
        for pair in &self.heading_pairs {
            check_domain(
                !pair.name.is_empty() && pair.name.len() <= MAX_META_TEXT,
                "app.headingPairs.name",
            )?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CustomValue {
    Text { value: String },
    I4 { value: i32 },
    R8 { value: String },
    Bool { value: bool },
    FileTime { value: String },
    Other { kind: String, value: String },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CustomProperty {
    pub name: String,
    pub value: CustomValue,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentProperties {
    #[serde(default, skip_serializing_if = "CoreProperties::is_empty")]
    pub core: CoreProperties,
    #[serde(default, skip_serializing_if = "AppProperties::is_empty")]
    pub app: AppProperties,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom: Vec<CustomProperty>,
}

impl DocumentProperties {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.core.is_empty() && self.app.is_empty() && self.custom.is_empty()
    }

    pub fn validate(&self) -> Result<(), ModelError> {
        self.core.validate()?;
        self.app.validate()?;
        check_domain(self.custom.len() <= MAX_META_ITEMS, "custom")?;
        for property in &self.custom {
            check_domain(
                !property.name.is_empty() && property.name.len() <= MAX_META_TOKEN,
                "custom.name",
            )?;
            match &property.value {
                CustomValue::Text { value }
                | CustomValue::R8 { value }
                | CustomValue::FileTime { value } => {
                    check_domain(value.len() <= MAX_META_TEXT, "custom.value")?;
                }
                CustomValue::Other { kind, value } => {
                    check_domain(
                        !kind.is_empty() && kind.len() <= MAX_META_TOKEN,
                        "custom.value.kind",
                    )?;
                    check_domain(value.len() <= MAX_META_TEXT, "custom.value")?;
                }
                CustomValue::I4 { .. } | CustomValue::Bool { .. } => {}
            }
        }
        Ok(())
    }
}

fn check_text(value: &Option<String>, max: usize, field: &'static str) -> Result<(), ModelError> {
    if let Some(value) = value {
        check_domain(value.len() <= max, field)?;
    }
    Ok(())
}

fn check_domain(condition: bool, property: &'static str) -> Result<(), ModelError> {
    if condition {
        Ok(())
    } else {
        Err(ModelError::PropertyValueOutOfDomain { property })
    }
}
