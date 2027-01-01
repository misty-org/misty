//! The person's own permit, as Hub shows and changes it. Only their own window can, and what lets agents do more first
//! asks for Touch ID or the computer's password, because an agent that works on the screen could press the switch.

use misty_agents::permits::person::{
    Done, Exception, OutsideFolder, Part, PermitFile, PersonPermit, Whom,
};
use misty_agents::permits::provider_rules::{self, ProviderRule};
use serde::Serialize;
use tauri::{AppHandle, Webview};

use super::permission_commands::{person_agrees, require_person_window};

/// The most lines of the record that are shown.
const MOST_DONE: usize = 200;
const MOST_EXCEPTIONS: usize = 200;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastingYes {
    id: String,
    label: String,
    chat: String,
    since: u64,
    until: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermitView {
    everyone: Part,
    exceptions: Vec<Exception>,
    currency: String,
    /// What agents spent by themselves in the last 30 days.
    spent_cents: u64,
    yeses: Vec<LastingYes>,
    outside: Vec<OutsideFolder>,
}

fn said(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn view(permit: PersonPermit, spent_cents: u64) -> PermitView {
    let now = misty_agents::permits::person::now();
    PermitView {
        everyone: permit.everyone,
        exceptions: permit.exceptions,
        currency: permit.currency,
        spent_cents,
        yeses: permit
            .yeses
            .into_iter()
            .filter(|yes| yes.until.is_none_or(|until| now < until))
            .map(|yes| LastingYes {
                id: yes.id,
                label: yes.label,
                chat: yes.chat,
                since: yes.since,
                until: yes.until,
            })
            .collect(),
        outside: permit.outside,
    }
}

#[tauri::command]
pub async fn permit_read(webview: Webview) -> Result<PermitView, String> {
    require_person_window(&webview)?;
    let file = PermitFile::default();
    let spent = file.purchases().map_err(said)?;
    let spent = spent.iter().map(|one| one.cents).sum();
    Ok(view(file.read().map_err(said)?, spent))
}

/// What agents changed, and what was refused, the newest first.
#[tauri::command]
pub async fn permit_record(webview: Webview) -> Result<Vec<Done>, String> {
    require_person_window(&webview)?;
    PermitFile::default().recorded(MOST_DONE).map_err(said)
}

/// The rules the person set in Claude Code and Codex themselves, which hold those agents here too.
#[tauri::command]
pub async fn permit_provider_rules(webview: Webview) -> Result<Vec<ProviderRule>, String> {
    require_person_window(&webview)?;
    provider_rules::all().map_err(said)
}

/// Changes what holds for everyone, or for one agent, project, chat or Bot. `part` is the whole of it, and an exception
/// without one is removed.
#[tauri::command]
pub async fn permit_set(
    app: AppHandle,
    webview: Webview,
    whom: Option<Whom>,
    name: String,
    part: Option<Part>,
) -> Result<(), String> {
    require_person_window(&webview)?;
    let file = PermitFile::default();
    let before = part_of(&file.read().map_err(said)?, whom.as_ref());
    let wanted = part.clone().unwrap_or_default();
    if wanted.loosens(&before, whom.is_none()) {
        person_agrees(&app).await?;
    }
    // Something else may have changed it while the person was asked, and their yes was to this change only.
    file.change(|permit| {
        if part_of(permit, whom.as_ref()) != before {
            return Err("The permit changed in the meantime. Try again.".to_owned());
        }
        put(permit, whom, name, part)
    })
    .map_err(said)?
}

fn part_of(permit: &PersonPermit, whom: Option<&Whom>) -> Part {
    match whom {
        None => permit.everyone.clone(),
        Some(whom) => permit
            .exceptions
            .iter()
            .find(|one| one.whom == *whom)
            .map(|one| one.part.clone())
            .unwrap_or_default(),
    }
}

fn put(
    permit: &mut PersonPermit,
    whom: Option<Whom>,
    name: String,
    part: Option<Part>,
) -> Result<(), String> {
    let Some(whom) = whom else {
        permit.everyone = part.unwrap_or_default();
        return Ok(());
    };
    let Some(part) = part else {
        permit.exceptions.retain(|one| one.whom != whom);
        return Ok(());
    };
    if let Some(one) = permit.exceptions.iter_mut().find(|one| one.whom == whom) {
        one.part = part;
    } else if permit.exceptions.len() >= MOST_EXCEPTIONS {
        return Err("There are too many exceptions. Remove one first.".to_owned());
    } else {
        permit.exceptions.push(Exception { whom, name, part });
    }
    Ok(())
}

/// The currency the limits are in. The same number can be worth more in another one, so that is asked about too.
#[tauri::command]
pub async fn permit_currency_set(
    app: AppHandle,
    webview: Webview,
    currency: String,
) -> Result<(), String> {
    require_person_window(&webview)?;
    if currency.len() != 3 || !currency.bytes().all(|letter| letter.is_ascii_uppercase()) {
        return Err("Unknown currency.".to_owned());
    }
    let file = PermitFile::default();
    let permit = file.read().map_err(said)?;
    if permit.everyone.month_cents.is_some_and(|most| most > 0) && permit.currency != currency {
        person_agrees(&app).await?;
    }
    file.change(|permit| permit.currency = currency)
        .map_err(said)
}

/// Takes back something the person said yes to for longer than once.
#[tauri::command]
pub async fn permit_yes_take_back(webview: Webview, id: String) -> Result<(), String> {
    require_person_window(&webview)?;
    PermitFile::default()
        .change(|permit| permit.yeses.retain(|yes| yes.id != id))
        .map_err(said)
}

/// Agents started in this folder outside Misty have to ask again.
#[tauri::command]
pub async fn permit_outside_take_back(webview: Webview, folder: String) -> Result<(), String> {
    require_person_window(&webview)?;
    PermitFile::default()
        .change(|permit| permit.outside.retain(|one| one.folder != folder))
        .map_err(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exception_is_added_changed_and_removed() {
        let mut permit = PersonPermit::default();
        let codex = || Some(Whom::Provider("codex".to_owned()));
        let small = Part {
            purchase_cents: Some(500),
            ..Part::default()
        };
        put(
            &mut permit,
            codex(),
            "Codex".to_owned(),
            Some(Part::default()),
        )
        .unwrap();
        put(&mut permit, codex(), String::new(), Some(small.clone())).unwrap();
        assert_eq!(permit.exceptions.len(), 1);
        assert_eq!(permit.exceptions[0].name, "Codex");
        assert_eq!(part_of(&permit, codex().as_ref()), small);
        put(&mut permit, codex(), String::new(), None).unwrap();
        assert!(permit.exceptions.is_empty());
        assert_eq!(permit.everyone, Part::default());
    }
}
