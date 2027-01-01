use crate::sheets::formula::Expr;
use serde::{Deserialize, Serialize};

use crate::sheets::model::ids::SheetId;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DefinedName {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<SheetId>,
    pub formula: Expr,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    #[serde(default, skip_serializing_if = "NameAttributes::is_empty")]
    pub attributes: NameAttributes,
}

impl DefinedName {
    #[must_use]
    pub fn hidden(&self) -> bool {
        self.attributes.hidden
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NameAttributes {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub function: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vb_procedure: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub xlm: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function_group_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortcut_key: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub publish_to_server: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub workbook_parameter: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_menu: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_bar: Option<String>,
}

impl NameAttributes {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
