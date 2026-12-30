//! Linear: issues that are new, changed, labelled or assigned, and what people write in an issue a chat works on.

use rusqlite::params;
use serde_json::{json, Value};

use super::requests::{service_now, set_clock, since, Trouble};
use super::{clip, iso, same_name, time_of, Happened, Inner, Seen, Trigger, Who};

const ADDRESS: &str = "https://api.linear.app/graphql";
const PAGE: usize = 20;
const MOST_PAGES: usize = 5;
/// The issues whose comments are followed, the newest first.
const MOST_ISSUES: usize = 50;

const ISSUES: &str = "query($filter: IssueFilter, $after: String) {
  issues(first: 20, after: $after, orderBy: updatedAt, filter: $filter) {
    pageInfo { hasNextPage endCursor }
    nodes {
      id identifier title description url createdAt updatedAt
      creator { id email name } assignee { id email name } state { name } team { id key name } project { name }
      labels(first: 20) { nodes { name } }
      history(first: 20) { nodes {
        id createdAt updatedAt actor { id email name } addedLabels { name } toAssignee { id email name } fromState { name } toState { name }
      } }
    }
  }
}";

const COMMENTS: &str = "query($filter: CommentFilter) {
  comments(first: 50, filter: $filter) { nodes { id body createdAt url user { id email name } issue { id } } }
}";

fn sign_in(token: &str) -> String {
    let token = token.trim();
    if token.starts_with("lin_api_") {
        token.to_owned()
    } else {
        format!("Bearer {token}")
    }
}

async fn ask(
    inner: &Inner,
    id: &str,
    token: &str,
    query: &str,
    variables: Value,
) -> Result<(Value, Option<i64>), Trouble> {
    let asked = json!({
        "url": ADDRESS, "method": "POST",
        "headers": { "Content-Type": "application/json", "Authorization": sign_in(token) },
        "body": json!({ "query": query, "variables": variables }).to_string(),
    });
    let answer = inner.ask_service(id, "Linear", asked).await?;
    if let Some(error) = answer.body["errors"].get(0) {
        if error["extensions"]["code"] == "RATELIMITED" {
            let until = super::now() + 15 * 60_000;
            inner.rest(id, until);
            return Err(Trouble::Wait(until));
        }
        let why = error["extensions"]["userPresentableMessage"]
            .as_str()
            .or(error["message"].as_str())
            .unwrap_or("Linear couldn't answer.");
        return Err(Trouble::Failed(clip(why, 300)));
    }
    if answer.status >= 400 || answer.body["data"].is_null() {
        return Err(Trouble::Failed("Linear couldn't answer.".into()));
    }
    Ok((answer.body["data"].clone(), answer.date))
}

/// Only the ID and the address count, because everyone picks their own name.
fn who(user: &Value, me: &str) -> Who {
    let Some(id) = user["id"].as_str() else {
        return Who::Unknown;
    };
    if id == me {
        return Who::Owner;
    }
    let mut names = vec![id.to_owned()];
    names.extend(user["email"].as_str().map(str::to_owned));
    Who::Person(names)
}

fn names(nodes: &Value) -> Vec<String> {
    nodes
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|each| each["name"].as_str().map(str::to_owned))
        .collect()
}

/// Whether an issue was given to the one the block waits for: the key's own account, or who is named.
fn is_assignee(trigger: &Trigger, user: &Value, me: &str) -> bool {
    let Some(id) = user["id"].as_str() else {
        return false;
    };
    match trigger.text("assignee") {
        "" => id == me,
        wanted => {
            wanted == id
                || user["email"]
                    .as_str()
                    .is_some_and(|email| email.eq_ignore_ascii_case(wanted))
        }
    }
}

fn happened(
    trigger: &Trigger,
    issue: &Value,
    key: &str,
    at: i64,
    actor: &Value,
    me: &str,
    change: Value,
) -> Happened {
    let labels = names(&issue["labels"]["nodes"]);
    let words = match trigger.event() {
        "created" => "New issue",
        "labelled" => "Labelled",
        "assigned" => "Assigned",
        _ => "Changed",
    };
    let identifier = issue["identifier"].as_str().unwrap_or_default();
    Happened {
        key: format!("linear:{key}"),
        at,
        title: format!(
            "{words}: {identifier} {}",
            issue["title"].as_str().unwrap_or_default()
        ),
        who: who(actor, me),
        output: json!({
            "event": trigger.event(),
            "id": issue["id"],
            "identifier": identifier,
            "title": issue["title"],
            "text": clip(issue["description"].as_str().unwrap_or_default(), 20_000),
            "url": issue["url"],
            "state": issue["state"]["name"],
            "team": issue["team"]["key"],
            "project": issue["project"]["name"],
            "labels": labels,
            "assignee": issue["assignee"]["name"],
            "author": actor["name"],
            "change": change,
        }),
        about: json!({
            "place": issue["team"]["id"], "placeName": issue["team"]["name"], "channel": issue["team"]["key"],
            "thread": issue["id"], "labels": labels, "project": issue["project"]["name"], "url": issue["url"],
        }),
        chat: None,
    }
}

/// What of one issue is new for this block.
fn news(trigger: &Trigger, issue: &Value, from: i64, me: &str) -> Vec<Happened> {
    let label = trigger.text("label");
    let has = |all: &[String]| all.iter().any(|name| same_name(name, label));
    let own = names(&issue["labels"]["nodes"]);
    // For a new label it is the label that was put on that counts, not the ones that were there.
    if trigger.event() != "labelled" && !label.is_empty() && !has(&own) {
        return Vec::new();
    }
    let created = time_of(&issue["createdAt"]);
    let id = issue["id"].as_str().unwrap_or_default();
    let mut found = Vec::new();
    if created >= from {
        let counts = match trigger.event() {
            "created" => true,
            "labelled" => !own.is_empty() && (label.is_empty() || has(&own)),
            "assigned" => is_assignee(trigger, &issue["assignee"], me),
            _ => false,
        };
        if counts {
            let key = format!("{id}:created");
            found.push(happened(
                trigger,
                issue,
                &key,
                created,
                &issue["creator"],
                me,
                Value::Null,
            ));
        }
    }
    for entry in issue["history"]["nodes"].as_array().into_iter().flatten() {
        // Linear adds what the same person changes a moment later to the entry that is there.
        let at = time_of(&entry["createdAt"]).max(time_of(&entry["updatedAt"]));
        let added = names(&entry["addedLabels"]);
        let counts = at >= from
            && match trigger.event() {
                "changed" => true,
                "labelled" => !added.is_empty() && (label.is_empty() || has(&added)),
                "assigned" => is_assignee(trigger, &entry["toAssignee"], me),
                _ => false,
            };
        if !counts {
            continue;
        }
        let change = json!({
            "from": entry["fromState"]["name"], "to": entry["toState"]["name"],
            "labels": added, "assignee": entry["toAssignee"]["name"],
        });
        let key = format!("history:{}", entry["id"].as_str().unwrap_or_default());
        found.push(happened(
            trigger,
            issue,
            &key,
            at,
            &entry["actor"],
            me,
            change,
        ));
    }
    found
}

pub(super) async fn look(
    inner: &Inner,
    trigger: &Trigger,
    account: &Value,
) -> Result<Seen, Trouble> {
    let token = account["accessToken"].as_str().unwrap_or_default();
    let id = &trigger.account;
    let mut cursor = trigger.cursor.clone();
    if !cursor["me"].is_string() {
        let (said, date) = ask(inner, id, token, "query { viewer { id } }", json!({})).await?;
        set_clock(&mut cursor, date);
        let me = said["viewer"]["id"]
            .as_str()
            .ok_or_else(|| Trouble::Failed("Linear didn't say whose key this is.".into()))?;
        cursor["me"] = json!(me);
    }
    let me = cursor["me"].as_str().unwrap_or_default().to_owned();
    let from = since(&cursor);
    let began = service_now(&cursor);
    let mut filter = json!({ "updatedAt": { "gte": iso(from) } });
    if !trigger.text("team").is_empty() {
        filter["team"] = json!({ "key": { "eqIgnoreCase": trigger.text("team") } });
    }
    if !trigger.text("project").is_empty() {
        filter["project"] = json!({ "name": { "eqIgnoreCase": trigger.text("project") } });
    }
    let mut events = Vec::new();
    let mut after = Value::Null;
    let trial = trigger.cursor["trial"] == true;
    for page in 1..=MOST_PAGES {
        let (said, _) = ask(
            inner,
            id,
            token,
            ISSUES,
            json!({ "filter": filter, "after": after }),
        )
        .await?;
        let nodes = said["issues"]["nodes"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for issue in &nodes {
            events.extend(news(trigger, issue, from, &me));
        }
        let more = said["issues"]["pageInfo"]["hasNextPage"] == true && nodes.len() >= PAGE;
        if !more || trial {
            break;
        }
        if page == MOST_PAGES {
            tracing::warn!("more Linear issues changed than one look reads");
        }
        after = said["issues"]["pageInfo"]["endCursor"].clone();
    }
    if !trial {
        events.extend(comments(inner, trigger, token, from, &me).await?);
    }
    cursor["since"] = json!(began);
    Ok(Seen { events, cursor })
}

/// What people wrote in the issues whose chats this block started. It goes to those chats.
async fn comments(
    inner: &Inner,
    trigger: &Trigger,
    token: &str,
    from: i64,
    me: &str,
) -> Result<Vec<Happened>, Trouble> {
    let threads = inner
        .threads_of(trigger, MOST_ISSUES)
        .map_err(Trouble::Failed)?;
    if threads.is_empty() {
        return Ok(Vec::new());
    }
    let filter = json!({ "issue": { "id": { "in": threads } }, "createdAt": { "gte": iso(from) } });
    let (said, _) = ask(
        inner,
        &trigger.account,
        token,
        COMMENTS,
        json!({ "filter": filter }),
    )
    .await?;
    let mut found = Vec::new();
    for comment in said["comments"]["nodes"].as_array().into_iter().flatten() {
        let (Some(id), Some(issue)) = (comment["id"].as_str(), comment["issue"]["id"].as_str())
        else {
            continue;
        };
        if inner
            .posted(&trigger.account, id)
            .map_err(Trouble::Failed)?
        {
            continue;
        }
        let at = time_of(&comment["createdAt"]);
        let who = who(&comment["user"], me);
        // The key belongs to the owner and to their automations alike. While one worked, a comment under that name
        // may be its own, and an answer to itself would go round for ever. So the owner is asked.
        let perhaps = matches!(who, Who::Owner)
            && inner
                .worked_at(&trigger.workflow, at)
                .map_err(Trouble::Failed)?;
        let text = clip(comment["body"].as_str().unwrap_or_default(), 12_000);
        if !perhaps
            && trigger.allows(&who)
            && inner
                .pick_folder(trigger, issue, &text)
                .map_err(Trouble::Failed)?
        {
            continue;
        }
        let Some((chat, mut about)) = inner.chat_in(trigger, issue).map_err(Trouble::Failed)?
        else {
            continue;
        };
        about["perhaps"] = json!(perhaps);
        let name = comment["user"]["name"].as_str().unwrap_or("Someone");
        found.push(Happened {
            key: format!("linear:comment:{id}"),
            at,
            title: format!(
                "{name} wrote in {}",
                about["title"].as_str().unwrap_or("an issue")
            ),
            who,
            output: json!({ "author": name, "text": text, "url": comment["url"] }),
            about,
            chat: Some(chat),
        });
    }
    Ok(found)
}

/// Writes in an issue. The ID is ours and written down first, so the comment is never taken for someone's answer.
pub(super) async fn write(
    inner: &Inner,
    account: &str,
    issue: &str,
    text: &str,
) -> Result<(), Trouble> {
    let values = inner.account_values(account).map_err(Trouble::Failed)?;
    let token = values["accessToken"].as_str().unwrap_or_default();
    let id = uuid::Uuid::new_v4().to_string();
    inner
        .store
        .run(
            "INSERT OR IGNORE INTO own_posts (account, id, at) VALUES (?1, ?2, ?3)",
            params![account, id, super::now()],
        )
        .map_err(Trouble::Failed)?;
    let query =
        "mutation($input: CommentCreateInput!) { commentCreate(input: $input) { success } }";
    let input = json!({ "input": { "id": id, "issueId": issue, "body": text } });
    let (said, _) = ask(inner, account, token, query, input).await?;
    if said["commentCreate"]["success"] == true {
        Ok(())
    } else {
        Err(Trouble::Failed("Linear didn't take the comment.".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trigger(event: &str, label: &str) -> Trigger {
        Trigger {
            workflow: "w".into(),
            block: "b".into(),
            kind: "linear_trigger".into(),
            account: "a".into(),
            values: json!({ "event": event, "label": label }),
            cursor: Value::Null,
        }
    }

    fn issue() -> Value {
        json!({
            "id": "i", "identifier": "ENG-1", "title": "T", "createdAt": "2026-01-01T00:00:00Z",
            "creator": { "id": "me" }, "assignee": { "id": "me" }, "labels": { "nodes": [{ "name": "Bug" }] },
            "history": { "nodes": [{
                "id": "h", "createdAt": "2026-01-02T00:00:00Z", "actor": { "id": "p", "email": "p@x.y" },
                "addedLabels": [{ "name": "Bug" }], "toAssignee": { "id": "me" },
            }] },
        })
    }

    #[test]
    fn only_what_is_new_counts() {
        let later = time_of(&json!("2026-01-01T12:00:00Z"));
        assert_eq!(news(&trigger("created", ""), &issue(), 0, "me").len(), 1);
        assert!(news(&trigger("created", ""), &issue(), later, "me").is_empty());
        let assigned = news(&trigger("assigned", ""), &issue(), later, "me");
        assert_eq!(assigned.len(), 1);
        assert!(
            matches!(&assigned[0].who, Who::Person(names) if names.contains(&"p@x.y".to_owned()))
        );
        assert!(news(&trigger("assigned", ""), &issue(), later, "you").is_empty());
        assert_eq!(
            news(&trigger("labelled", "bug"), &issue(), later, "me").len(),
            1
        );
        assert!(news(&trigger("labelled", "idea"), &issue(), later, "me").is_empty());
    }
}
