//! Keeps a Bot to the teams its card names.

use serde_json::Value;

use crate::tools::gate::{BotCardScope, GateInput};

/// The inputs of a `teams` tool that name a task by its id.
pub const TASK_ID_FIELDS: &[&str] = &["taskId", "relatedTaskId", "parentTaskId", "afterTaskId"];

/// The input of a `teams` tool that names a project by its id.
pub const PROJECT_ID_FIELD: &str = "projectId";

/// The card's list of projects holds folders too.
fn is_team_id(entry: &str) -> bool {
    !entry.contains(['/', '\\']) && !entry.starts_with("ssh:")
}

impl BotCardScope {
    /// The signed `allowed_projects` list names teams by id, beside the folders a Bot may code in.
    pub(super) fn allowed_teams(&self) -> impl Iterator<Item = &str> {
        self.allowed_projects
            .iter()
            .map(String::as_str)
            .filter(|entry| is_team_id(entry))
    }

    /// Whether the card keeps its Bot to certain teams. A card that names none leaves that to its Spaces.
    pub fn limits_teams(&self) -> bool {
        self.allowed_teams().next().is_some()
    }

    pub fn allows_team(&self, team_id: &str) -> bool {
        !self.limits_teams() || self.allowed_teams().any(|allowed| allowed == team_id)
    }
}

/// Whether the input names something by id in this field. Anything but a blank counts, so a wrong type is refused.
pub fn names_an_id(params: &Value, field: &str) -> bool {
    match params.get(field) {
        None | Some(Value::Null) => false,
        Some(Value::String(id)) => !id.trim().is_empty(),
        Some(_) => true,
    }
}

/// What stands between a call and the teams the card names.
pub(crate) enum TeamLimit {
    /// Teams the owner would have to add to the card.
    Missing(Vec<String>),
    Refused(&'static str),
}

/// A card that names teams keeps its Bot to them, whatever the mode or its approvals say. A project can be shared by
/// several teams, so every one of them has to be on the card.
pub(crate) fn check_team_limits(input: &GateInput<'_>) -> Option<TeamLimit> {
    if input.domain != "teams" || !input.card.limits_teams() {
        return None;
    }
    let mut missing = Vec::new();
    let mut need = |id: &str| {
        let id = id.trim();
        if !input.card.allows_team(id) && !missing.iter().any(|known| known == id) {
            missing.push(id.to_owned());
        }
    };

    if names_an_id(input.params, "teamId") {
        match input.params["teamId"].as_str() {
            Some(id) => need(id),
            None => return Some(TeamLimit::Refused("teamId has to be an id.")),
        }
    } else if matches!(input.action, "task_list" | "task_search") {
        return Some(TeamLimit::Refused(
            "This Bot's card names the teams it works with, so say which one in teamId.",
        ));
    } else if input.action == "comment_edit" && !names_an_id(input.params, "taskId") {
        return Some(TeamLimit::Refused(
            "This Bot's card names the teams it works with, so say which task the comment is on in taskId.",
        ));
    }
    // A label is seen on every team's tasks.
    if matches!(input.action, "label_manage" | "label_delete") {
        return Some(TeamLimit::Refused(
            "Labels belong to the whole Space, and this Bot's card names the teams it works with.",
        ));
    }
    if let Some(teams) = input.params.get("teamIds").filter(|ids| !ids.is_null()) {
        let ids: Option<Vec<&str>> = teams
            .as_array()
            .and_then(|ids| ids.iter().map(Value::as_str).collect());
        match ids {
            Some(ids) => ids.into_iter().for_each(&mut need),
            None => return Some(TeamLimit::Refused("teamIds has to be a list of ids.")),
        }
    }

    let names_more = TASK_ID_FIELDS
        .iter()
        .chain([&PROJECT_ID_FIELD])
        .any(|field| names_an_id(input.params, field));
    if names_more {
        match input.involved_teams {
            Some(teams) if !teams.is_empty() => teams.iter().for_each(|id| need(id)),
            _ => return Some(TeamLimit::Refused(
                "This Bot's card names the teams it works with, and Misty couldn't check whose task or project that is.",
            )),
        }
    }
    if missing.iter().any(|id| !is_team_id(id)) {
        return Some(TeamLimit::Refused("That isn't the id of a team."));
    }
    (!missing.is_empty()).then_some(TeamLimit::Missing(missing))
}

#[cfg(test)]
#[path = "team_limits_tests.rs"]
mod tests;
