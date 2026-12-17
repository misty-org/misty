//! Orca linear/issues/{linear-issue-mutations,linear-issue-write-support}.
//! Literal GraphQL variables only, confirmed against the requested team.
use super::super::linear_auth_header;
use super::*;

async fn graphql(auth: &StoredTrackerAuth, query: &str, variables: Value) -> Result<Value, String> {
    if auth.site_url.as_deref() != Some("https://linear.app") {
        return Err(DENIED.into());
    }
    let result = request(
        provider::client()?
            .post("https://api.linear.app/graphql")
            .header(
                reqwest::header::AUTHORIZATION,
                linear_auth_header(&auth.access_token),
            )
            .json(&json!({"query":query,"variables":variables})),
        false,
    )
    .await?;
    if !result["errors"].is_null() && !result["errors"].as_array().is_some_and(Vec::is_empty) {
        return Err(DENIED.into());
    }
    Ok(result["data"].clone())
}

// Orca's TEAMS_QUERY is supported across Linear clients. Bind the key the
// person entered to one concrete team ID, checking identity on every page.
async fn team(auth: &StoredTrackerAuth, key: &str) -> Result<Value, String> {
    let mut actor = None;
    let mut cursor: Option<String> = None;
    for _ in 0..20 {
        let data=graphql(auth,"query MistyTeam($after:String) { viewer { id displayName } teams(first:100,after:$after) {nodes{id name key} pageInfo{hasNextPage endCursor}} }",json!({"after":cursor})).await?;
        let viewer = identifier(&data["viewer"]["id"])?;
        if actor.get_or_insert_with(|| viewer.to_owned()).as_str() != viewer {
            return Err(STALE.into());
        }
        let nodes = data["teams"]["nodes"]
            .as_array()
            .filter(|v| v.len() <= 100)
            .ok_or(DENIED)?;
        let mut matches = nodes.iter().filter(|row| row["key"] == key);
        if let Some(team) = matches.next() {
            if matches.next().is_some() {
                return Err(STALE.into());
            }
            return Ok(json!({"viewer":data["viewer"],"team":team}));
        }
        let info = &data["teams"]["pageInfo"];
        if info["hasNextPage"] != true {
            break;
        }
        let next = text(&info["endCursor"])?;
        if cursor.as_deref() == Some(next) {
            return Err(DENIED.into());
        }
        cursor = Some(next.to_owned());
    }
    Err(DENIED.into())
}

// Orca fetchAllTeamStates / TEAM_STATES_QUERY. Keep the order shown by
// Linear and require the issue's current state to belong to this team.
async fn workflow(auth: &StoredTrackerAuth, actor: &str, issue: &Value) -> Option<Workflow> {
    let id = identifier(&issue["team"]["id"]).ok()?;
    let current = identifier(&issue["state"]["id"]).ok()?;
    let mut cursor: Option<String> = None;
    let mut ids = HashSet::new();
    let mut states = Vec::new();
    for _ in 0..4 {
        let data = graphql(auth,
            "query TeamStates($id:String!, $after:String) { viewer { id } team(id:$id) { id states(first:100,after:$after) {nodes{id name position} pageInfo{hasNextPage endCursor}} } }",
            json!({"id":id,"after":cursor})).await.ok()?;
        if data["viewer"]["id"] != actor || data["team"]["id"] != id {
            return None;
        }
        let page = &data["team"]["states"];
        for row in page["nodes"].as_array().filter(|v| v.len() <= 100)? {
            let id = identifier(&row["id"]).ok()?.to_owned();
            if !ids.insert(id.clone()) {
                return None;
            }
            let name = text(&row["name"]).ok()?.to_owned();
            states.push((
                row["position"].as_f64()?,
                Transition {
                    id: id.clone(),
                    name: name.clone(),
                    to_id: id,
                    to: name,
                },
            ));
        }
        if !page["pageInfo"]["hasNextPage"].as_bool()? {
            states.sort_by(|(a, l), (b, r)| a.total_cmp(b).then_with(|| l.id.cmp(&r.id)));
            let name = states.iter().find(|(_, v)| v.id == current)?.1.name.clone();
            let options = states
                .into_iter()
                .map(|(_, v)| v)
                .filter(|v| v.id != current)
                .collect();
            return Some(Workflow {
                id: current.into(),
                name,
                options,
            });
        }
        let next = text(&page["pageInfo"]["endCursor"]).ok()?;
        if cursor.as_deref() == Some(next) {
            return None;
        }
        cursor = Some(next.into());
    }
    None
}

pub(super) async fn load(auth: &StoredTrackerAuth, target: &Target) -> Result<Snapshot, String> {
    let data=match target {
        Target::Create{key}=>team(auth,key).await?,
        Target::Edit{id,..}=>graphql(auth,"query MistyEdit($id:String!) { viewer {id displayName} issue(id:$id){id identifier updatedAt title description priority state{id} team{id key name}} }",json!({"id":id})).await?
    };
    let person = &data["viewer"];
    let actor = identifier(&person["id"])?;
    let viewer = text(&person["displayName"])?;
    let (team, title, description, priority, updated) = match target {
        Target::Create { .. } => (&data["team"], "", Some("".to_owned()), 0, ""),
        Target::Edit { key, id } => {
            let issue = &data["issue"];
            if issue["id"] != *id
                || issue["identifier"] != *key
                || issue["team"]["key"].as_str() != key.split_once('-').map(|v| v.0)
            {
                return Err(STALE.into());
            }
            let description = match issue.get("description") {
                Some(Value::Null) => Some("".to_owned()),
                Some(Value::String(v)) if v.len() <= 32000 && !v.contains('\r') => Some(v.clone()),
                _ => None,
            };
            (
                &issue["team"],
                text(&issue["title"])?,
                description,
                issue["priority"]
                    .as_u64()
                    .filter(|n| *n <= 4)
                    .ok_or(DENIED)? as u8,
                text(&issue["updatedAt"])?,
            )
        }
    };
    Ok(Snapshot {
        actor: actor.into(),
        destination: identifier(&team["id"])?.into(),
        updated: updated.into(),
        editor: Editor {
            viewer: viewer.into(),
            project: format!("{} · {}", text(&team["key"])?, text(&team["name"])?),
            title: title.into(),
            description,
            priority: Some(priority),
            types: vec![],
            workflow: match target {
                Target::Edit { .. } => workflow(auth, actor, &data["issue"]).await,
                Target::Create { .. } => None,
            },
            ticket: String::new(),
            revision: String::new(),
        },
    })
}

pub(super) async fn apply(
    auth: &StoredTrackerAuth,
    snapshot: &Snapshot,
    c: &Change,
) -> Result<String, String> {
    let old = &snapshot.editor;
    let mut changes = json!({});
    let transition = c.transition(old)?;
    if let Some(state) = transition {
        changes["stateId"] = json!(state.id);
    }
    if old.title != c.title {
        changes["title"] = json!(c.title);
    }
    if matches!(&c.target, Target::Create { .. }) || old.priority != c.priority {
        changes["priority"] = json!(c.priority);
    }
    if old.description != c.description {
        changes["description"] = json!(c.description);
    }
    let (data, expected) = match &c.target {
        Target::Create { .. } => {
            let id = uuid::Uuid::new_v4().to_string();
            changes["teamId"] = json!(snapshot.destination);
            changes["id"] = json!(id);
            let data=graphql(auth,"mutation MistyCreate($input:IssueCreateInput!) {issueCreate(input:$input){success issue{id identifier title team{id} description priority}}}",json!({"input":changes})).await.map_err(|_|UNKNOWN)?;
            (data["issueCreate"].clone(), id)
        }
        Target::Edit { id, .. } => {
            let data=graphql(auth,"mutation MistyUpdate($id:String!, $input:IssueUpdateInput!) {issueUpdate(id:$id,input:$input){success issue{id identifier title state{id} team{id} description priority}}}",json!({"id":id,"input":changes})).await.map_err(|_|UNKNOWN)?;
            (data["issueUpdate"].clone(), id.clone())
        }
    };
    let row = &data["issue"];
    let key = row["identifier"]
        .as_str()
        .filter(|s| provider::key(s))
        .ok_or(UNKNOWN)?;
    if data["success"] != true
        || row["id"] != expected
        || row["title"] != c.title
        || row["team"]["id"] != snapshot.destination
        || transition.is_some_and(|v| row["state"]["id"] != v.to_id)
        || row["priority"].as_u64() != c.priority.map(u64::from)
        || (c.description.is_some()
            && row["description"].as_str().unwrap_or("") != c.description.as_deref().unwrap_or(""))
        || match &c.target {
            Target::Edit { key: k, .. } => key != k,
            Target::Create { key: k } => key.split_once('-').map(|v| v.0) != Some(k.as_str()),
        }
    {
        return Err(UNKNOWN.into());
    }
    Ok(key.into())
}
