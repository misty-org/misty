//! Adapted from Orca github/project-view/project-field-mutations.ts, MIT © 2026 Lovecast Inc.
//! One reviewed custom cell, no batch edits or implicit retries.
use super::*;
use tokio::sync::Mutex;
static WRITING: Mutex<()> = Mutex::const_new(());

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Change {
    item_id: String,
    item_revision: String,
    field_id: String,
    value: Value,
}

impl Change {
    fn prepare(&self, project_id: &str, page: &Page) -> Checked<(String, Value)> {
        let row = page
            .rows
            .iter()
            .find(|r| r.id == self.item_id && !r.limited && r.revision == self.item_revision)
            .ok_or(CHANGED)?;
        let field = page
            .fields
            .iter()
            .find(|f| f.id == self.field_id)
            .ok_or(CHANGED)?;
        let current = row.values.get(&self.field_id);
        let mut vars = json!({"projectId":project_id,"itemId":row.id,"fieldId":field.id});
        let (arg, op, value) = if self.value.is_null() {
            if current.is_none() {
                return Err(CHANGED.into());
            }
            ("", "clearProjectV2ItemFieldValue", "")
        } else {
            let input = text(&self.value)?;
            if input.trim().is_empty() || current == Some(&input) {
                return Err(CHANGED.into());
            }
            vars["value"] = json!(input);
            match field.kind.as_str() {
                "SINGLE_SELECT" | "ITERATION" => {
                    if !field.options.iter().any(|o| o.id == input) {
                        return Err(CHANGED.into());
                    }
                    let part = if field.kind == "ITERATION" {
                        "value:{iterationId:$value}"
                    } else {
                        "value:{singleSelectOptionId:$value}"
                    };
                    (",$value:String!", "updateProjectV2ItemFieldValue", part)
                }
                "TEXT" => (
                    ",$value:String!",
                    "updateProjectV2ItemFieldValue",
                    "value:{text:$value}",
                ),
                "DATE" => {
                    let date = chrono::NaiveDate::parse_from_str(&input, "%Y-%m-%d")
                        .map_err(|_| "Enter a valid date.")?;
                    if input.len() != 10 || date.to_string() != input {
                        return Err(CHANGED.into());
                    }
                    (
                        ",$value:Date!",
                        "updateProjectV2ItemFieldValue",
                        "value:{date:$value}",
                    )
                }
                "NUMBER" => {
                    let n = input
                        .parse::<f64>()
                        .ok()
                        .filter(|n| n.is_finite() && n.abs() <= 9007199254740991.0)
                        .ok_or("Enter a valid number.")?;
                    if current.is_some_and(|s| s.parse::<f64>() == Ok(n)) {
                        return Err(CHANGED.into());
                    }
                    vars["value"] = json!(n);
                    (
                        ",$value:Float!",
                        "updateProjectV2ItemFieldValue",
                        "value:{number:$value}",
                    )
                }
                _ => return Err(CHANGED.into()),
            }
        };
        let query = format!(
            "mutation($projectId:ID!,$itemId:ID!,$fieldId:ID!{arg}) {{
          change: {op}(input:{{ projectId:$projectId itemId:$itemId fieldId:$fieldId {value} }}) {{
          projectV2Item {{ ...ProjectItem }}
        }} }}\n{}",
            wire::ITEM
        );
        Ok((query, vars))
    }
    fn confirm(&self, repo: &str, page: &mut Page, data: &Value) -> Checked<()> {
        let url = page
            .rows
            .iter()
            .find(|r| r.id == self.item_id)
            .ok_or(UNKNOWN)?
            .url
            .clone();
        page.rows.clear();
        page.fill(
            repo,
            &json!({"pageInfo":{"hasNextPage":false},"nodes":[&data["change"]["projectV2Item"]]}),
        )
        .map_err(|_| UNKNOWN)?;
        let saved = page
            .rows
            .first()
            .filter(|r| !r.limited && r.id == self.item_id && r.url == url)
            .ok_or(UNKNOWN)?;
        let value = saved.values.get(&self.field_id);
        let field = page
            .fields
            .iter()
            .find(|f| f.id == self.field_id)
            .ok_or(UNKNOWN)?;
        match (value, self.value.as_str()) {
            (None, None) if self.value.is_null() => Ok(()),
            (Some(a), Some(b))
                if a == b
                    || (field.kind == "NUMBER"
                        && a.parse::<f64>().is_ok_and(|n| b.parse::<f64>() == Ok(n))) =>
            {
                Ok(())
            }
            _ => Err(UNKNOWN.into()),
        }
    }
}

#[tauri::command]
pub async fn repo_github_change_project_field<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    request: Request,
    change: Change,
) -> Checked<()> {
    if request.expected.is_none() {
        return Err(CHANGED.into());
    }
    let _lock = WRITING
        .try_lock()
        .map_err(|_| "Wait for the current GitHub project update to finish.")?;
    let check = || verify(&webview, &request.account);
    let (project_id, mut page) = request.read(check).await?;
    let (query, vars) = change.prepare(&project_id, &page)?;
    check()?;
    let data = wire::graphql(&query, vars).await.map_err(|_| UNKNOWN)?;
    check()?;
    change.confirm(&target(&request.remote)?, &mut page, &data)
}

#[cfg(test)]
mod tests;
