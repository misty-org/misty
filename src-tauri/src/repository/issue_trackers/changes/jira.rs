//! Orca jira-issue-create-metadata.ts and jira-issue-mutations.ts.
//! Jira Cloud only. Do not flatten mentions, embeds or marked text on edit.
use super::super::jira_request;
use super::*;
use reqwest::Method;

fn numeric(v: &Value) -> Result<&str, &'static str> {
    text(v)
        .ok()
        .filter(|s| s.len() <= 32 && s.bytes().all(|c| c.is_ascii_digit()))
        .ok_or(DENIED)
}
async fn get(auth: &StoredTrackerAuth, path: &str) -> Result<Value, String> {
    request(
        jira_request(&provider::client()?, Method::GET, auth, path)?,
        false,
    )
    .await
}

fn encode(input: &str) -> Value {
    if input.is_empty() {
        return Value::Null;
    }
    let rows: Vec<Value> = input
        .split('\n')
        .map(|line| {
            if line.is_empty() {
                json!({"type":"paragraph","content":[]})
            } else {
                json!({"type":"paragraph","content":[{"type":"text","text":line}]})
            }
        })
        .collect();
    json!({"type":"doc","version":1,"content":rows})
}

fn decode(doc: &Value) -> Option<String> {
    if doc.is_null() {
        return Some(String::new());
    }
    if doc["type"] != "doc" || doc["version"] != 1 || doc.as_object()?.len() != 3 {
        return None;
    }
    let mut rows = Vec::new();
    for row in doc["content"].as_array()? {
        if row["type"] != "paragraph"
            || row
                .as_object()?
                .keys()
                .any(|k| k != "type" && k != "content")
        {
            return None;
        }
        let mut line = String::new();
        if let Some(content) = row.get("content") {
            for span in content.as_array()? {
                if span["type"] != "text" || span.as_object()?.len() != 2 {
                    return None;
                }
                line.push_str(span["text"].as_str()?);
            }
        }
        if line.contains(['\n', '\r']) {
            return None;
        }
        rows.push(line);
    }
    let result = rows.join("\n");
    (result.len() <= 32000).then_some(result)
}

async fn types(auth: &StoredTrackerAuth, id: &str) -> Result<Vec<IssueType>, String> {
    let meta = get(
        auth,
        &format!("issue/createmeta/{id}/issuetypes?maxResults=100"),
    )
    .await?;
    let rows = meta["issueTypes"]
        .as_array()
        .or_else(|| meta["values"].as_array())
        .ok_or(DENIED)?;
    let mut options = Vec::new();
    for row in rows.iter().take(100).filter(|row| row["subtask"] != true) {
        let id = numeric(&row["id"])?;
        if options.iter().any(|v: &IssueType| v.id == id) {
            return Err(DENIED.into());
        }
        options.push(IssueType {
            id: id.into(),
            name: text(&row["name"])?.into(),
        });
    }
    if options.is_empty() {
        return Err(DENIED.into());
    }
    options.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(options)
}

async fn issue(auth: &StoredTrackerAuth, id: &str, key: &str) -> Result<Value, String> {
    if !id.bytes().all(|c| c.is_ascii_digit()) {
        return Err(STALE.into());
    }
    let row = get(
        auth,
        &format!("issue/{id}?fields=summary,description,project,updated,status"),
    )
    .await?;
    if row["key"] != key || row["id"] != id {
        return Err(STALE.into());
    }
    Ok(row["fields"].clone())
}

// Orca jira-transition-queries.ts requests expanded transition fields.
// Never fall back to unexpanded rows or guess values for required fields.
async fn workflow(auth: &StoredTrackerAuth, id: &str, status: &Value) -> Option<Workflow> {
    let current = numeric(&status["id"]).ok()?;
    let name = text(&status["name"]).ok()?.to_owned();
    let data = get(
        auth,
        &format!("issue/{id}/transitions?expand=transitions.fields"),
    )
    .await
    .ok()?;
    let rows = data["transitions"].as_array().filter(|v| v.len() <= 200)?;
    let mut options = Vec::new();
    let mut seen = HashSet::new();
    for row in rows {
        let id = numeric(&row["id"]).ok()?;
        if !seen.insert(id) {
            return None;
        }
        let to = &row["to"];
        let to_id = numeric(&to["id"]).ok()?;
        if to_id == current
            || row.get("isAvailable").is_some_and(|flag| flag != true)
            || !row["fields"]
                .as_object()
                .is_some_and(|fields| fields.values().all(|field| field["required"] == false))
        {
            continue;
        }
        options.push(Transition {
            id: id.into(),
            name: text(&row["name"]).ok()?.into(),
            to_id: to_id.into(),
            to: text(&to["name"]).ok()?.into(),
        });
    }
    options.sort_by(|a, b| a.id.cmp(&b.id));
    Some(Workflow {
        id: current.into(),
        name,
        options,
    })
}

pub(super) async fn load(auth: &StoredTrackerAuth, target: &Target) -> Result<Snapshot, String> {
    provider::jira_site(auth.site_url.as_deref().ok_or(DENIED)?)?;
    let person = get(auth, "myself").await?;
    let actor = text(&person["accountId"])?;
    let viewer = text(&person["displayName"])?;
    let (project, title, description, updated, types, workflow) = match target {
        Target::Create { key } => {
            let project = get(auth, &format!("project/{key}")).await?;
            if project["key"] != *key || project["archived"] == true {
                return Err(STALE.into());
            }
            let choices = types(auth, numeric(&project["id"])?).await?;
            (
                project,
                String::new(),
                Some(String::new()),
                String::new(),
                choices,
                None,
            )
        }
        Target::Edit { key, id } => {
            let data = issue(auth, id, key).await?;
            (
                data["project"].clone(),
                text(&data["summary"])?.to_owned(),
                data.get("description").and_then(decode),
                text(&data["updated"])?.to_owned(),
                vec![],
                workflow(auth, id, &data["status"]).await,
            )
        }
    };
    let code = text(&project["key"])?;
    if target.key().split('-').next() != Some(code) {
        return Err(STALE.into());
    }
    Ok(Snapshot {
        actor: actor.into(),
        destination: numeric(&project["id"])?.into(),
        updated,
        editor: Editor {
            viewer: viewer.into(),
            project: format!("{code} · {}", text(&project["name"])?),
            title,
            description,
            priority: None,
            types,
            workflow,
            revision: String::new(),
            ticket: String::new(),
        },
    })
}

pub(super) async fn apply(
    owner: &Owner,
    auth: &StoredTrackerAuth,
    snapshot: &Snapshot,
    c: &Change,
) -> Result<String, String> {
    let mut fields = json!({});
    if c.title != snapshot.editor.title {
        fields["summary"] = json!(c.title);
    }
    if c.description != snapshot.editor.description {
        fields["description"] = encode(c.description.as_deref().ok_or(INVALID)?);
    }
    let client = provider::client()?;
    let transition = c.transition(&snapshot.editor)?;
    let (id, key) = match &c.target {
        Target::Create { key } => {
            fields["issuetype"] = json!({"id":c.issue_type.as_ref().ok_or(INVALID)?});
            fields["project"] = json!({"id":snapshot.destination});
            let req =
                jira_request(&client, Method::POST, auth, "issue")?.json(&json!({"fields":fields}));
            let result = request(req, false).await.map_err(|_| UNKNOWN)?;
            let issue_key = result["key"]
                .as_str()
                .filter(|k| provider::key(k) && k.split('-').next() == Some(key.as_str()))
                .ok_or(UNKNOWN)?;
            (
                numeric(&result["id"]).map_err(|_| UNKNOWN)?.to_owned(),
                issue_key.to_owned(),
            )
        }
        Target::Edit { id, key } => {
            let req = match transition {
                Some(action) => jira_request(
                    &client,
                    Method::POST,
                    auth,
                    &format!("issue/{id}/transitions"),
                )?
                .json(&json!({"transition":{"id":action.id}})),
                None => jira_request(&client, Method::PUT, auth, &format!("issue/{id}"))?
                    .json(&json!({"fields":fields})),
            };
            request(req, true).await.map_err(|_| UNKNOWN)?;
            (id.clone(), key.clone())
        }
    };
    owner
        .require(&auth.provider, &auth.connection_id)
        .await
        .map_err(|_| UNKNOWN)?;
    let readback = issue(auth, &id, &key).await.map_err(|_| UNKNOWN)?;
    if readback["summary"] != c.title
        || readback["project"]["id"] != snapshot.destination
        || transition.is_some_and(|v| readback["status"]["id"] != v.to_id)
        || (fields.get("description").is_some()
            && decode(&readback["description"]) != c.description)
    {
        return Err(UNKNOWN.into());
    }
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_blank_lines_and_refuses_to_flatten_rich_adf() {
        for input in ["Issue", "a\n\nb", "", "日本語\n安全"] {
            assert_eq!(decode(&encode(input)).as_deref(), Some(input));
        }
        let mut rich = encode("Hi");
        rich["content"][0]["content"][0]["marks"] = json!([{"type":"strong"}]);
        assert!(decode(&rich).is_none());
        assert!(
            decode(&json!({"version":1,"type":"doc","content":[{"type":"codeBlock"}]})).is_none()
        );
    }
}
