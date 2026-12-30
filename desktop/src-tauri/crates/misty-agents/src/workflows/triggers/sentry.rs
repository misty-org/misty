//! Sentry: errors that are new, and ones that came back after someone had fixed them.

use serde_json::{json, Value};

use super::requests::{service_now, set_clock, since, Answer, Trouble};
use super::{clip, time_of, Happened, Inner, Seen, Trigger, Who};

pub(super) fn check(name: &str) -> Result<(), String> {
    let fits = !name.is_empty()
        && name.len() <= 100
        && name
            .chars()
            .all(|char| char.is_ascii_alphanumeric() || matches!(char, '-' | '_'));
    if fits {
        Ok(())
    } else {
        Err(format!(
            "{name} isn't the short name Sentry shows in its addresses."
        ))
    }
}

fn home(account: &Value) -> &'static str {
    match account["region"].as_str().map(str::trim) {
        Some("de") => "https://de.sentry.io",
        _ => "https://sentry.io",
    }
}

pub(super) async fn look(
    inner: &Inner,
    trigger: &Trigger,
    account: &Value,
) -> Result<Seen, Trouble> {
    let (organization, project) = (trigger.text("organization"), trigger.text("project"));
    check(organization).map_err(Trouble::Failed)?;
    check(project).map_err(Trouble::Failed)?;
    let token = account["apiKey"].as_str().unwrap_or_default().trim();
    let base = format!("{}/api/0", home(account));
    let get = |path: String| {
        let asked = json!({
            "url": format!("{base}{path}"), "headers": { "Authorization": format!("Bearer {token}") },
        });
        inner.ask_service(&trigger.account, "Sentry", asked)
    };
    let returning = trigger.event() == "returning";
    let query = if returning {
        "is%3Aregressed&sort=date"
    } else {
        "is%3Aunresolved&sort=new"
    };
    let answer: Answer = get(format!(
        "/projects/{organization}/{project}/issues/?query={query}&limit=50"
    ))
    .await?;
    if answer.status != 200 {
        return Err(Trouble::Failed(format!(
            "Sentry doesn't show {organization}/{project} to this key. Check the names and what the key may read."
        )));
    }
    let mut cursor = trigger.cursor.clone();
    set_clock(&mut cursor, answer.date);
    let from = since(&cursor);
    let began = service_now(&cursor);
    let mut events = Vec::new();
    for issue in answer.body.as_array().into_iter().flatten() {
        let id = issue["id"].as_str().unwrap_or_default();
        if id.is_empty() || !id.chars().all(|char| char.is_ascii_digit()) {
            continue;
        }
        if !returning {
            let at = time_of(&issue["firstSeen"]);
            if at >= from {
                events.push(happened("new", id.to_owned(), at, project, issue));
            }
            continue;
        }
        if time_of(&issue["lastSeen"]) < from {
            continue;
        }
        // The list doesn't say when it came back. The issue's own history does.
        let whole = get(format!("/organizations/{organization}/issues/{id}/"))
            .await?
            .body;
        let back = whole["activity"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|each| each["type"] == "set_regression")
            .max_by_key(|each| time_of(&each["dateCreated"]));
        if let Some(back) = back.filter(|back| time_of(&back["dateCreated"]) >= from) {
            let key = format!("{id}:{}", back["id"].as_str().unwrap_or_default());
            events.push(happened(
                "returning",
                key,
                time_of(&back["dateCreated"]),
                project,
                issue,
            ));
        }
    }
    cursor["since"] = json!(began);
    Ok(Seen { events, cursor })
}

fn happened(event: &str, key: String, at: i64, project: &str, issue: &Value) -> Happened {
    let title = issue["title"].as_str().unwrap_or_default();
    let words = if event == "new" {
        "New error"
    } else {
        "Back again"
    };
    Happened {
        key: format!("sentry:{event}:{key}"),
        at,
        title: format!("{words}: {title}"),
        // An error comes from the person's own project and not from someone who writes to them.
        who: Who::Nobody,
        output: json!({
            "event": event,
            "id": issue["id"],
            "shortId": issue["shortId"],
            "title": clip(title, 2_000),
            "culprit": issue["culprit"],
            "level": issue["level"],
            "project": project,
            "count": issue["count"],
            "users": issue["userCount"],
            "firstSeen": issue["firstSeen"],
            "lastSeen": issue["lastSeen"],
            "url": issue["permalink"],
        }),
        about: json!({ "project": project, "url": issue["permalink"] }),
        chat: None,
    }
}
