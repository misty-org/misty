//! The person's own permit, on each call of an agent: where it may go, a yes that still counts, and what is written down.
//! The file and its rules are in `crate::permits::person`.

use super::*;
use crate::permits::person::{
    computers_of, now as today, Done, Line, PermitFile, Reach, Said as Held, Who, Yes, DAY,
};
use crate::permits::StartedBy;

/// A yes for one chat ends by itself, so old chats don't fill the list.
const CHAT_YES: u64 = 30 * DAY;

/// How the chat of an agent from outside Misty is called here. It lasts as long as its program.
pub(crate) const OUTSIDE: &str = "outside_";

pub(super) fn is_outside(config: &HostMcpRun) -> bool {
    config.session_id.starts_with(OUTSIDE)
}

/// What an agent from outside can't have: Misty would have to start its next turn.
fn needs_a_chat(spec: &crate::tools::ActionSpec) -> bool {
    matches!(spec.domain, "agents" | "goals" | "swarm" | "wake")
}

/// How long a yes to a question can count.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Lasts {
    /// For this call, or for the rest of the run.
    Run,
    Chat,
    Always,
}

impl Lasts {
    /// What the question tells the windows that show it.
    fn word(self) -> Option<&'static str> {
        match self {
            Self::Run => None,
            Self::Chat => Some("chat"),
            Self::Always => Some("always"),
        }
    }
}

/// A step that sees what the person's own sign-ins show.
pub(super) fn in_own_tabs(spec: &crate::tools::ActionSpec, arguments: &Value) -> bool {
    crate::permits::person::reaches_of(spec, arguments).contains(&Reach::SignedInTabs)
}

/// Who a run is, for the permit's exceptions.
fn who(config: &HostMcpRun) -> Who {
    Who {
        provider: config.provider.clone(),
        folders: config.card.allowed_projects.clone(),
        chat: config.session_id.clone(),
        bot: config.bot_over_it().to_owned(),
    }
}

impl RunRuntime {
    pub(super) fn line(&self) -> Line {
        let mut line = vec![who(&self.config)];
        line.extend(self.above.who.iter().cloned());
        let own = match (&self.permit, self.config.origin_kind.as_str()) {
            (Some(permit), _) => permit.given.started_by,
            (None, "agent") => StartedBy::Agent,
            (None, _) => StartedBy::Unsaid,
        };
        Line {
            who: line,
            started_by: if self.above.who.is_empty() {
                own
            } else {
                self.above.started_by
            },
        }
    }
}

/// What the person's permit makes of a decision the other rules came to. It only ever holds back. With an ask that comes
/// from the permit alone goes what a yes to it covers.
pub(super) fn hold(
    decision: GateDecision,
    now: &RunNow,
    spec: &crate::tools::ActionSpec,
    arguments: &Value,
) -> (GateDecision, Option<Approved>) {
    if !matches!(decision, GateDecision::Allow | GateDecision::Ask { .. }) {
        return (decision, None);
    }
    if is_outside(&now.config) && needs_a_chat(spec) {
        let why = format!("{} works only in a chat in Misty.", spec.title);
        return (GateDecision::deny(why), None);
    }
    let permit = PermitFile::default().read_or_ask();
    match permit.says(&now.line, spec, arguments) {
        Held::Yes => (decision, None),
        Held::No(why) => (GateDecision::deny(why), None),
        Held::Ask { reach, alone, why } => match decision {
            GateDecision::Ask { reason, add } => (
                GateDecision::Ask {
                    reason: format!("{reason} {why}").trim().to_owned(),
                    add,
                },
                None,
            ),
            _ => (
                GateDecision::Ask {
                    reason: why,
                    add: None,
                },
                Some(place_yes(&reach, alone, now, spec, arguments)),
            ),
        },
    }
}

/// A yes to a place counts for everything an agent does there, not only for the step that asked.
fn place_yes(
    reach: &[Reach],
    alone: bool,
    now: &RunNow,
    spec: &crate::tools::ActionSpec,
    arguments: &Value,
) -> Approved {
    let asked = approval_for(spec, arguments, None, now);
    let goes_to = |one| reach.contains(&one);
    let device = computers_of(arguments).join(" ");
    let server = str_arg(arguments, "server");
    Approved {
        action: if alone {
            format!("alone {}", asked.action)
        } else {
            format!("places {}", json!(reach))
        },
        page: String::new(),
        rule: String::new(),
        space_id: String::new(),
        place: String::new(),
        site: if goes_to(Reach::Websites) || goes_to(Reach::LocalServers) {
            asked.site
        } else {
            String::new()
        },
        target: match (goes_to(Reach::OtherComputers), goes_to(Reach::McpServers)) {
            (true, _) => device,
            (_, true) => server,
            _ if alone => asked.target,
            _ => String::new(),
        },
        sources: HashSet::new(),
        held: String::new(),
        ..asked
    }
}

/// How long a yes to this may count. What speaks to others or can't be undone is asked about in each run, and a Bot's
/// own card says what it may always do.
pub(super) fn lasts(
    config: &HostMcpRun,
    spec: &crate::tools::ActionSpec,
    arguments: &Value,
    for_the_run: bool,
) -> Lasts {
    let may_last = for_the_run
        && config.caller == CallerKind::OrdinaryChat
        && config.bot_over_it().is_empty()
        && !config.session_id.trim().is_empty()
        && !matches!(
            spec.full_name().as_str(),
            "agents.start" | "command.install"
        );
    let changes_for_good = spec.speaks()
        || spec.destructive()
        || matches!(
            spec.effective_safety(arguments),
            ActionSafety::Destructive | ActionSafety::Admin
        )
        || spec.effective_audience(arguments) != ResultAudience::OwnerOnly;
    match (may_last, changes_for_good) {
        (false, _) => Lasts::Run,
        (true, true) => Lasts::Chat,
        (true, false) => Lasts::Always,
    }
}

pub(super) fn with_length(mut details: Value, lasts: Lasts) -> Value {
    if let (Some(word), Some(details)) = (lasts.word(), details.as_object_mut()) {
        details.insert("lasts".to_owned(), json!(word));
    }
    details
}

/// The question a lasting yes answered, if one covers this.
pub(super) fn earlier_yes(config: &HostMcpRun, asked: &Approved) -> Option<String> {
    PermitFile::default()
        .read_or_ask()
        .counting(&config.session_id, today())
        .find(|yes| {
            serde_json::from_value::<Approved>(yes.about.clone())
                .is_ok_and(|about| about.covers(asked))
        })
        .map(|yes| yes.id.clone())
}

/// Keeps a yes for as long as the person said, and no longer than it may count.
pub(super) fn keep_yes(
    config: &HostMcpRun,
    asked: &Approved,
    label: &str,
    question: &str,
    always: bool,
    lasts: Lasts,
) {
    let (chat, until) = match (lasts, always) {
        (Lasts::Run, _) => return,
        (Lasts::Always, true) => (String::new(), None),
        _ => (config.session_id.clone(), Some(today() + CHAT_YES)),
    };
    let Ok(about) = serde_json::to_value(asked) else {
        return;
    };
    let yes = Yes {
        id: question.to_owned(),
        label: label.to_owned(),
        about,
        chat,
        since: today(),
        until,
    };
    let kept = PermitFile::default().change(|permit| {
        permit
            .yeses
            .retain(|one| one.about != yes.about || one.chat != yes.chat);
        permit.yeses.push(yes);
    });
    if let Err(error) = kept {
        tracing::warn!(%error, "a lasting yes couldn't be kept, so the person is asked again");
    }
}

/// What a call was about, in one line. Never what it wrote or sent.
fn named(arguments: &Value) -> String {
    let field = [
        "url",
        "path",
        "to",
        "server",
        "title",
        "name",
        "branch",
        "projectId",
    ]
    .into_iter()
    .find_map(|field| {
        arguments[field]
            .as_str()
            .map(str::trim)
            .filter(|t| !t.is_empty())
    });
    let Some(text) = field else {
        return String::new();
    };
    // An address can carry a key after its path.
    let text = text.split(['?', '#']).next().unwrap_or_default();
    text.chars().take(160).collect()
}

impl HostMcpServer {
    /// Holds a helper to what holds the agent that started it.
    pub(crate) fn work_for(&self, run_token: &str, parent_job: &str, parent_chat: &str) {
        let mut runs = lock(&self.runs);
        let above = runs
            .values()
            .find(|run| run.config.job_id == parent_job)
            .map(RunRuntime::line)
            .unwrap_or_else(|| Line {
                who: vec![Who {
                    chat: parent_chat.to_owned(),
                    ..Who::default()
                }],
                started_by: StartedBy::Agent,
            });
        if let Some(run) = runs.get_mut(run_token) {
            run.above = above;
        }
    }

    /// Who a run is and works for, for the app, which knows nothing of runs.
    pub(super) fn line_of(&self, run_token: &str) -> Value {
        let line = lock(&self.runs).get(run_token).map(RunRuntime::line);
        serde_json::to_value(line).unwrap_or_default()
    }

    /// Writes down a step that changed something, and every step that was refused.
    pub(super) fn write_down(
        &self,
        run_token: &str,
        raw_name: &str,
        arguments: &Value,
        approved: bool,
        outcome: &CallOutcome,
    ) {
        let Some(spec) =
            split_tool_name(raw_name).and_then(|(domain, action)| lookup(&domain, &action))
        else {
            return;
        };
        let said = &outcome.result["structuredContent"];
        let result = match said["status"].as_str() {
            Some("refused") => "refused",
            Some("unknown") => "unknown",
            _ if !outcome.allowed => return,
            _ if outcome.result["isError"] == true => "failed",
            _ => "done",
        };
        if result != "refused" && spec.effective_safety(arguments) == ActionSafety::Read {
            return;
        }
        let Some(config) = lock(&self.runs)
            .get(run_token)
            .map(|run| run.config.clone())
        else {
            return;
        };
        if person::is_person(&config) {
            return;
        }
        let by = match result {
            "refused" => said["rule"].as_str().unwrap_or("permission_gate"),
            _ if approved => "you",
            _ => "permit",
        };
        PermitFile::default().record(&Done {
            at: today(),
            action: spec.full_name(),
            title: spec.title.to_owned(),
            target: named(arguments),
            provider: config.provider.clone(),
            chat: config.session_id.clone(),
            by: by.to_owned(),
            result: result.to_owned(),
        });
    }
}
