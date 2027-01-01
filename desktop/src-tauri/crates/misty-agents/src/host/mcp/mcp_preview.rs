//! `--dry-run`: what the rules would say to a call now, without asking the owner anything and without doing it.

use serde_json::{json, Value};

use super::{
    approval_for, evaluate_call, lock, offered, permit, person, ActionSafety, AgentWorktreePolicy,
    CallToClear, GateDecision, GateInput, HostMcpServer,
};
use crate::host::bots::bot_helpers::HelperPlan;
use crate::tools::{right_of, ActionSpec, CallerKind};

/// What would come of it.
enum Would {
    Allow(String),
    Ask(String),
    Refuse(String),
    /// Something only looked at when it is really done decides too.
    Depends(String),
}

impl HostMcpServer {
    /// What a call would do, which right it needs, and whether it is allowed, asks the owner or is refused.
    pub(crate) async fn what_would_happen(
        &self,
        run_token: &str,
        spec: &'static ActionSpec,
        input: &Value,
    ) -> Value {
        let (says, why) = match self.would(run_token, spec, input).await {
            Would::Allow(why) => ("allowed", why),
            Would::Ask(why) => ("asks the person", why),
            Would::Refuse(why) => ("refused", why),
            Would::Depends(why) => ("decided when it is done", why),
        };
        let right = right_of(spec, input);
        let does = match spec.effective_safety(input) {
            ActionSafety::Read => "only reads",
            ActionSafety::Destructive => "takes something away for good",
            _ if spec.speaks() => "changes something other people see",
            _ => "changes something",
        };
        json!({
            "dryRun": true,
            "would": spec.summary,
            "action": spec.full_name(),
            "input": input,
            "does": does,
            "right": right,
            "permit": right.and_then(crate::permits::group_of).map(|group| format!("{group:?}").to_lowercase()),
            "answer": says,
            "why": why,
        })
    }

    async fn would(&self, run_token: &str, spec: &'static ActionSpec, input: &Value) -> Would {
        let found = lock(&self.runs)
            .get(run_token)
            .map(|run| (run.config.clone(), run.view()));
        let Some((config, view)) = found else {
            return Would::Refuse(super::RUN_OVER_MESSAGE.to_owned());
        };
        if person::is_person(&config) {
            if !person::serves(spec) {
                return Would::Refuse("It works only in a chat with an agent in Misty.".to_owned());
            }
            return match self.question_for_person(&config, spec, input).await {
                Some(why) => Would::Ask(why),
                None => Would::Allow(String::new()),
            };
        }
        let listed = config.allowed_tools.as_ref();
        if !offered(spec, &view) || listed.is_some_and(|all| !all.contains(&spec.full_name())) {
            return Would::Refuse("This chat doesn't have it.".to_owned());
        }
        let teams = if spec.domain == "teams" {
            match self.lookup_involved_teams(&config, input).await {
                Ok(teams) => teams,
                Err(why) => return Would::Refuse(why),
            }
        } else {
            None
        };
        let call = CallToClear {
            spec,
            arguments: input,
            call_id: None,
            job_id: &config.job_id,
            target_bot: None,
            involved_teams: teams.as_deref(),
            install: None,
            only_asking: true,
            action: spec.id.as_host_action(),
            held: None,
        };
        let no = |outcome: super::CallOutcome| {
            let why = outcome.result["content"][0]["text"].as_str();
            Would::Refuse(why.unwrap_or_default().to_owned())
        };
        let now = match self.run_now(run_token, &call) {
            Ok(now) => now,
            Err(outcome) => return no(outcome),
        };
        if spec.domain == "bots" && matches!(spec.action, "delegate" | "ask") {
            return Would::Depends("What the other Bot may do counts too.".to_owned());
        }
        if now.planning && spec.effective_safety(input) != ActionSafety::Read {
            return Would::Refuse("Plan mode is read-only.".to_owned());
        }
        let permit = match self.look_at_permit(&now.config, &call, &now.taint).await {
            Ok(permit::Said { decision, .. }) => decision,
            Err(why) => return no(super::undecided(&spec.full_name(), why)),
        };
        let decision = evaluate_call(&GateInput {
            caller: now.config.caller,
            mode: now.config.mode,
            domain: spec.domain,
            action: spec.action,
            params: input,
            taint: &now.taint,
            card: &now.config.card,
            target_bot_card: None,
            involved_teams: teams.as_deref(),
            script_is_approved: now.config.script_is_approved,
            permit: permit.as_ref(),
            tab_url: now.tab_url.as_deref(),
        });
        let reason = match decision {
            GateDecision::Deny { reason } | GateDecision::LimitReached { reason } => {
                return Would::Refuse(reason);
            }
            GateDecision::Ask { reason, add } => Some((reason, add.is_none())),
            GateDecision::Allow => None,
        };
        // These are asked whatever was said before.
        let started = if (spec.domain, spec.action) == ("agents", "start") {
            let plan = self
                .control()
                .and_then(|control| control.plan_agents(&now.config, input));
            match plan {
                Ok(plan) => HelperPlan::requires_owner_confirmation(&plan),
                Err(why) => return Would::Refuse(why),
            }
        } else {
            None
        };
        let worktree = (spec.domain, spec.action) == ("worktree", "create")
            && now.config.caller == CallerKind::OrdinaryChat
            && super::read_agent_worktree_policy() == AgentWorktreePolicy::Ask;
        if let Some(why) = self.would_lose(&now.config, spec, input).await {
            return Would::Ask(why);
        }
        let asked = approval_for(spec, input, permit.as_ref(), &now);
        let (reason, can_cover) = match (reason, started) {
            (Some(asks), _) => asks,
            (None, Some(why)) => (why, true),
            (None, None) if worktree => {
                let why = "Hub › Git says to ask before an agent makes a worktree.";
                (why.to_owned(), true)
            }
            (None, None) => return Would::Allow(String::new()),
        };
        let for_the_run = can_cover && (!spec.speaks() || now.is_own_chat());
        if for_the_run && self.approved_for_run(run_token, &asked).is_some() {
            return Would::Allow("The person said yes to this earlier in the chat.".to_owned());
        }
        Would::Ask(reason)
    }
}
