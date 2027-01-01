// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use crate::docs::wasm::{WasmDocument, to_js};

pub const MAX_ROLES: usize = 64;
pub const MAX_ROLE_NAME: usize = 64;
pub const MAX_ASSIGNMENTS: usize = 10_000;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FormRole {
    pub name: String,
    pub color: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FormRoles {
    #[serde(default)]
    pub roles: Vec<FormRole>,
    #[serde(default)]
    pub assignments: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filling_as: Option<String>,
}

impl FormRoles {
    pub fn validated(mut self) -> Result<Self, String> {
        if self.roles.len() > MAX_ROLES {
            return Err(format!("A form can have at most {MAX_ROLES} roles."));
        }
        if self.assignments.len() > MAX_ASSIGNMENTS {
            return Err(format!(
                "A form can assign at most {MAX_ASSIGNMENTS} controls to roles."
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for role in &mut self.roles {
            role.name = role.name.trim().to_owned();
            if role.name.is_empty() {
                return Err("A role needs a name.".to_owned());
            }
            if role.name.chars().count() > MAX_ROLE_NAME {
                return Err(format!(
                    "A role's name can be at most {MAX_ROLE_NAME} characters."
                ));
            }
            if !seen.insert(role.name.clone()) {
                return Err(format!(
                    "Two roles are called \u{201c}{}\u{201d}.",
                    role.name
                ));
            }
            let color = role.color.trim_start_matches('#');
            if color.len() != 6 || !color.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(format!("\u{201c}{}\u{201d} is not a colour.", role.color));
            }
            role.color = color.to_ascii_uppercase();
        }
        self.assignments.retain(|_, role| seen.contains(role));
        if let Some(role) = &self.filling_as
            && !seen.contains(role)
        {
            return Err(format!("There is no role called \u{201c}{role}\u{201d}."));
        }
        Ok(self)
    }

    #[must_use]
    pub fn role_of(&self, control_id: Option<&str>) -> Option<&str> {
        control_id
            .and_then(|id| self.assignments.get(id))
            .map(String::as_str)
    }

    #[must_use]
    pub fn may_fill(&self, control_id: Option<&str>) -> bool {
        match (&self.filling_as, self.role_of(control_id)) {
            (Some(me), Some(theirs)) => me == theirs,
            _ => true,
        }
    }
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = formRoles)]
    #[must_use]
    pub fn form_roles_json(&self) -> String {
        serde_json::to_string(&self.form_roles).unwrap_or_else(|_| "{}".to_owned())
    }

    #[wasm_bindgen(js_name = setFormRoles)]
    pub fn set_form_roles(&mut self, json: &str) -> Result<(), JsValue> {
        self.set_form_roles_inner(json).map_err(to_js)
    }
}

impl WasmDocument {
    pub(crate) fn set_form_roles_inner(&mut self, json: &str) -> Result<(), String> {
        let roles: FormRoles = serde_json::from_str(json)
            .map_err(|error| format!("The form roles could not be read: {error}"))?;
        self.form_roles = roles.validated()?;
        Ok(())
    }
}
