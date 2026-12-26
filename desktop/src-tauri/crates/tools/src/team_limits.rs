//! Keeps a Bot to the teams its card names.

use serde_json::Value;

use crate::gate::{BotCardScope, GateDecision, GateInput};

/// The inputs of a `teams` tool that name a task by its id.
pub const TASK_ID_FIELDS: &[&str] = &["taskId", "relatedTaskId", "parentTaskId"];

/// The input of a `teams` tool that names a project by its id.
pub const PROJECT_ID_FIELD: &str = "projectId";

impl BotCardScope {
    /// The signed `allowed_projects` list names teams by id, beside the folders a Bot may code in.
    fn allowed_teams(&self) -> impl Iterator<Item = &str> {
        self.allowed_projects
            .iter()
            .map(String::as_str)
            .filter(|entry| !entry.contains(['/', '\\']) && !entry.starts_with("ssh:"))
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

/// A card that names teams keeps its Bot to them, whatever the mode or its approvals say. A project can be shared by
/// several teams, so every one of them has to be on the card.
pub(crate) fn check_team_limits(input: &GateInput<'_>) -> Option<GateDecision> {
    if input.domain != "teams" || !input.card.limits_teams() {
        return None;
    }
    let refuse = |reason: &str| {
        Some(GateDecision::Deny {
            reason: reason.to_owned(),
        })
    };
    let on_card = |team: &Value| {
        team.as_str()
            .is_some_and(|id| input.card.allows_team(id.trim()))
    };

    if names_an_id(input.params, "teamId") {
        if !on_card(&input.params["teamId"]) {
            return refuse("That team isn't on this Bot's card.");
        }
    } else if matches!(input.action, "task_list" | "task_search") {
        return refuse(
            "This Bot's card names the teams it works with, so say which one in teamId.",
        );
    }
    if let Some(teams) = input.params.get("teamIds").filter(|ids| !ids.is_null()) {
        if !teams.as_array().is_some_and(|ids| ids.iter().all(on_card)) {
            return refuse("Every team of a project has to be on this Bot's card.");
        }
    }

    let names_more = TASK_ID_FIELDS
        .iter()
        .chain([&PROJECT_ID_FIELD])
        .any(|field| names_an_id(input.params, field));
    if !names_more {
        return None;
    }
    match input.involved_teams {
        Some(teams) if !teams.is_empty() => {
            if teams.iter().all(|id| input.card.allows_team(id)) {
                None
            } else {
                refuse("That task or project belongs to a team that isn't on this Bot's card.")
            }
        }
        _ => refuse(
            "This Bot's card names the teams it works with, and Misty couldn't check whose task or project that is.",
        ),
    }
}

#[cfg(test)]
#[path = "team_limits_tests.rs"]
mod tests;
