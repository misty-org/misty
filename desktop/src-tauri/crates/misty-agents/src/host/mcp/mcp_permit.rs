//! What a run may do, by the permit it carries. A tool looks there first. Only what the permit can't know goes to the
//! server: whether a place in a Space is private, how much was done this hour, and words other people wrote.

use std::collections::BTreeMap;

use super::*;
use crate::host::mcp::permits::{OwnPermit, Permit};
use crate::host::runs::run_family::{listed_spaces, narrow_spaces, RunGrant};
use crate::permits::{Given, Mode};
use crate::tools::{Need, Rules};

/// The most of what was read on the web that one request tells the server by name.
const MOST_NAMED: usize = 3000;
/// How long a step waits to hear whether its permit still holds.
const HEARD_WAIT: Duration = Duration::from_secs(5);
/// The same while the live connection is down. Most likely nobody answers, and work on this computer shouldn't wait.
const UNHEARD_WAIT: Duration = Duration::from_millis(300);

/// Why a page's permit couldn't be looked at.
pub(super) enum Undecided {
    /// The owner stopped the run.
    Stopped,
    Refused(String),
    Unavailable(String),
}

/// What one call would do, in the words a permit uses.
struct Wanted {
    need: Need,
    space_id: String,
    place: Option<String>,
    audience: ResultAudience,
}

/// What a page's permit says about a call.
pub(super) struct Said {
    pub decision: Option<PermitDecision>,
    /// Nobody was asked. Where the call reaches the server, the server still decides the request as it comes.
    pub by_permit: bool,
}

/// The owner's own pages a run used on this computer, and how much of what it read outside the server was told.
#[derive(Default)]
pub(super) struct Reads {
    /// Each with whether something private was read there.
    pages: BTreeMap<Page, bool>,
    told: Told,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Told {
    pages: BTreeMap<Page, bool>,
    outside: bool,
    named: usize,
}

impl RunRuntime {
    /// Takes away what the run isn't given any more. It never gives anything back, whatever the server says: more takes
    /// its owner's signed yes, or a new run.
    fn hold_to(&mut self, given: &Given) {
        self.planning |= given.mode == Mode::Plan;
        self.taint.others |= !given.asked_by.is_empty();
        self.config.mode = self.config.mode.stricter(given.mode.into());
        let spaces = &mut self.config.card.allowed_spaces;
        *spaces = narrow_spaces(&listed_spaces(given), spaces);
    }

    /// What the server wasn't told yet, and what it will know once it was.
    fn untold(&self) -> Option<(String, Told)> {
        let mut pages = self.reads.pages.clone();
        for source in &self.taint.sources {
            if !source.page.is_space() {
                *pages.entry(source.page).or_default() |= source.private;
            }
        }
        let told = &self.reads.told;
        let new: BTreeMap<&str, bool> = pages
            .iter()
            .filter(|(page, private)| told.pages.get(page).is_none_or(|known| **private && !known))
            .map(|(page, private)| (page.as_str(), *private))
            .collect();
        let mut room = MOST_NAMED;
        let named: Vec<&String> = self
            .taint
            .outside
            .iter()
            .skip(told.named)
            .take_while(|name| {
                let fits = name.len() <= room;
                room = room.saturating_sub(name.len());
                fits
            })
            .collect();
        let outside = self.taint.from_outside;
        if new.is_empty() && named.is_empty() && outside == told.outside {
            return None;
        }
        let said = json!({ "pages": new, "outside": named, "outside_text": outside });
        let knows = Told {
            named: told.named + named.len(),
            pages,
            outside,
        };
        let plain = said.to_string();
        Some((
            url::form_urlencoded::byte_serialize(plain.as_bytes()).collect(),
            knows,
        ))
    }
}

impl HostMcpServer {
    /// Gives a run the permit it came with. Without one, the server is asked before each call.
    pub(crate) fn carry_permit(&self, run_token: &str, permit: Option<Arc<Permit>>) {
        if let Some(run) = lock(&self.runs).get_mut(run_token) {
            if let Some(permit) = &permit {
                run.hold_to(&permit.given);
            }
            run.permit = permit;
        }
    }

    /// Gives a run that works already what the server said in the end.
    pub(crate) fn take_grant(&self, run_token: &str, job_id: &str, granted: RunGrant) {
        let mut runs = lock(&self.runs);
        let run = runs.get_mut(run_token);
        let Some(run) = run.filter(|run| run.config.job_id == job_id) else {
            return;
        };
        run.config.run_pass_token = granted.pass;
        run.config.family_id = granted.family_id;
        let spaces = &mut run.config.card.allowed_spaces;
        *spaces = narrow_spaces(&granted.spaces, spaces);
        if let Some(permit) = &granted.permit {
            run.hold_to(&permit.given);
        }
        run.permit = granted.permit;
    }

    /// The agent of a chat may work before the server answered for its run. Its tools need that answer.
    pub(super) async fn has_answer(&self, run_token: &str) {
        let run = lock(&self.runs)
            .get(run_token)
            .map(|run| run.config.job_id.clone());
        if let (Some(run), Some(control)) = (run, self.control_opt()) {
            control.late_runs.answered(&run).await;
        }
    }

    /// What goes along with a run's next request, because what may leave this computer depends on it.
    pub(super) fn reads_to_tell(&self, config: &HostMcpRun) -> Option<(String, Told)> {
        lock(&self.runs)
            .get(&config.run_token)
            .filter(|run| run.config.job_id == config.job_id)?
            .untold()
    }

    pub(super) fn reads_told(&self, config: &HostMcpRun, knows: Told) {
        if let Some(run) = lock(&self.runs)
            .get_mut(&config.run_token)
            .filter(|run| run.config.job_id == config.job_id)
        {
            run.reads.told = knows;
        }
    }

    /// Remembers that a run used one of the owner's own pages here.
    pub(super) fn used_own_page(&self, run_token: &str, decision: Option<&PermitDecision>) {
        let Some(page) = decision
            .map(|decided| decided.page)
            .filter(|page| !page.is_space())
        else {
            return;
        };
        if let Some(run) = lock(&self.runs).get_mut(run_token) {
            run.reads.pages.entry(page).or_default();
        }
    }

    /// The run's permit as it holds now. It is read again only after someone changed the rules, or when it is old.
    async fn permit_now(&self, config: &HostMcpRun) -> Result<Option<Arc<Permit>>, Undecided> {
        let carried = lock(&self.runs)
            .get(&config.run_token)
            .filter(|run| run.config.job_id == config.job_id)
            .and_then(|run| run.permit.clone());
        let (Some(carried), Some(control), Some(trust)) =
            (carried, self.control_opt(), self.trust.as_ref())
        else {
            return Ok(None);
        };
        let permits = control.permits();
        if permits.holds(&carried, control.realtime.status().connected) {
            return Ok(Some(carried));
        }
        let Some(base) = config.api_base.as_deref().filter(|base| !base.is_empty()) else {
            return Ok(None);
        };
        let url = format!("{}/me/runs/permit", base.trim_end_matches('/'));
        let asked_at = permits.changes_so_far();
        let asked = self.ask_server(config, Method::GET, &url, None);
        // Work goes on without the server. What needs it is decided there, with the rules of that moment.
        let wait = if control.realtime.status().connected {
            HEARD_WAIT
        } else {
            UNHEARD_WAIT
        };
        let fresh = match tokio::time::timeout(wait, asked).await {
            Err(_) => permits.kept_longer(&carried),
            Ok(Ok(body)) => permits.read(trust, &body, asked_at),
            Ok(Err(why)) if why.stopped() => return Err(Undecided::Stopped),
            // What was allowed a while ago still is, unless someone changed it since.
            Ok(Err(why)) if !why.refused() => permits.kept_longer(&carried),
            Ok(Err(_)) => None,
        };
        let Some(fresh) = fresh.map(Arc::new) else {
            return Ok(None);
        };
        if let Some(run) = lock(&self.runs)
            .get_mut(&config.run_token)
            .filter(|run| run.config.job_id == config.job_id)
        {
            run.hold_to(&fresh.given);
            // Another step may have read a newer one meanwhile.
            match &run.permit {
                Some(held) if held.is_newer_than(&fresh) => return Ok(Some(Arc::clone(held))),
                _ => run.permit = Some(Arc::clone(&fresh)),
            }
        }
        Ok(Some(fresh))
    }

    /// What a page's permit says about one call. The permit the run carries is enough for what stays on this computer,
    /// and for a request the server decides as it comes. Anything else is asked first. The owner's own signed rules,
    /// as checked on this computer, always count, so a server someone broke into can never loosen them.
    pub(super) async fn look_at_permit(
        &self,
        config: &HostMcpRun,
        call: &CallToClear<'_>,
        taint: &TaintState,
    ) -> Result<Said, Undecided> {
        let (spec, arguments) = (call.spec, call.arguments);
        let permit = self.permit_now(config).await?;
        let Some(need) = need_of(spec.domain, spec.action, arguments) else {
            return Ok(Said {
                decision: None,
                by_permit: false,
            });
        };
        let wanted = Wanted {
            need,
            space_id: if need.page.is_space() {
                str_arg(arguments, "spaceId")
            } else {
                String::new()
            },
            place: place_of(need.page, arguments),
            audience: spec.effective_audience(arguments),
        };
        if let (Some(permit), None) = (&permit, call.held) {
            if let Some(decision) = self.permit_is_enough(config, permit, call, &wanted, taint) {
                return Ok(Said {
                    decision: Some(decision),
                    by_permit: true,
                });
            }
        }

        let (said, unreachable) = match call.held {
            Some(held) => (Some(held.clone()), None),
            None => match self.server_decision(config, spec, &wanted, taint).await {
                Ok(said) => (said, None),
                // The owner's own pages keep working offline, by the owner's own rules alone.
                Err(Undecided::Unavailable(why)) if !need.page.is_space() => (None, Some(why)),
                Err(why) => return Err(why),
            },
        };
        if need.page.is_space() && said.is_none() {
            return Err(Undecided::Unavailable(
                "Misty can't check this Space's permissions right now. Nothing was done.".into(),
            ));
        }
        let own = match permit.as_ref().and_then(|permit| permit.own(need.page)) {
            Some(own) => Some(own.clone()),
            None => self.own_permit(need.page).await,
        };
        let by_owner = own.map(|own| {
            let (name, kept) = said
                .as_ref()
                .map_or(("", false), |said| (said.space_name.as_str(), said.kept));
            self.decide_by(config, spec, &wanted, taint, &own, None, (name, kept))
        });
        let decision = match (said, by_owner, unreachable) {
            (Some(server), Some(owner), _) => Some(server.stricter(owner)),
            (None, None, Some(why)) => return Err(Undecided::Unavailable(why)),
            (server, owner, _) => server.or(owner),
        };
        Ok(Said {
            decision,
            by_permit: false,
        })
    }

    /// The permit's word on a call, where nobody knows better.
    fn permit_is_enough(
        &self,
        config: &HostMcpRun,
        permit: &Permit,
        call: &CallToClear<'_>,
        wanted: &Wanted,
        taint: &TaintState,
    ) -> Option<PermitDecision> {
        let (spec, page) = (call.spec, wanted.need.page);
        let own = permit.own(page)?;
        let (name, rules) = if page.is_space() {
            let space = permit.space(&wanted.space_id)?;
            (space.name.as_str(), Some(space.pages.get(&page)?))
        } else {
            ("", None)
        };
        let decision = self.decide_by(config, spec, wanted, taint, own, rules, (name, false));
        let enough = if !page.is_space() && !spec.is_server_routed() {
            wanted.audience == ResultAudience::OwnerOnly
                && !spec.starts_more
                // Only the server counts over all of the owner's computers.
                && (wanted.need.reads() || own.rules.changes_per_hour == 0)
        } else {
            match spec.effective_safety(call.arguments) {
                ActionSafety::Read => call
                    .action
                    .is_some_and(|action| requests::is_decided_as_it_comes(action, call.arguments)),
                ActionSafety::Destructive => false,
                // The server may still allow what the permit doesn't: it knows which pages only the owner can open.
                _ => {
                    decision.verdict == Verdict::Yes
                        && call.action.is_some_and(requests::is_one_change)
                }
            }
        };
        enough.then_some(decision)
    }

    fn decide_by(
        &self,
        config: &HostMcpRun,
        spec: &crate::tools::ActionSpec,
        wanted: &Wanted,
        taint: &TaintState,
        own: &OwnPermit,
        space: Option<&Rules>,
        (space_name, kept): (&str, bool),
    ) -> PermitDecision {
        decide(&PermitInput {
            need: wanted.need,
            space_id: &wanted.space_id,
            space_name,
            place: wanted.place.as_deref(),
            space,
            own: &own.rules,
            version: &own.version,
            speaks: spec.speaks(),
            own_chat: is_own_chat(config.caller, &config.card, taint),
            audience: wanted.audience,
            kept,
            sources: &taint.sources,
            changes_this_hour: self.changes.count(&wanted.space_id, wanted.need.page),
        })
    }

    /// The owner's own rules for a page, for a run that carries no permit.
    async fn own_permit(&self, page: Page) -> Option<OwnPermit> {
        let (control, trust) = (self.control_opt()?, self.trust.as_ref()?);
        Some(control.permits().own(&control.realtime, trust, page).await)
    }

    /// What the server decides before a call, or nothing for a run that never had a server.
    async fn server_decision(
        &self,
        config: &HostMcpRun,
        spec: &crate::tools::ActionSpec,
        wanted: &Wanted,
        taint: &TaintState,
    ) -> Result<Option<PermitDecision>, Undecided> {
        let base = config.api_base.as_deref().unwrap_or_default();
        if base.is_empty() || !self.current_run_pass(config).starts_with("mrp_") {
            return Ok(None);
        }
        let (need, base) = (wanted.need, base.trim_end_matches('/'));
        let asked = json!({
            "action": spec.full_name(),
            "page": need.page.as_str(),
            "rule": need.rule,
            "space_id": wanted.space_id,
            "place": wanted.place.as_deref().unwrap_or(""),
            "audience": audience_wire(wanted.audience),
            "outside_text": taint.from_outside,
            "read_outside": taint.outside,
        });
        let url = format!("{base}/me/runs/check");
        let answer = self
            .ask_server(config, Method::POST, &url, Some(asked))
            .await;
        let body = match answer {
            Ok(body) => body,
            Err(why) if why.stopped() => return Err(Undecided::Stopped),
            Err(why) if why.refused() => return Err(Undecided::Refused(why.to_string())),
            Err(why) => {
                return Err(Undecided::Unavailable(format!(
                    "Misty can't check what you may do here right now. Nothing was done. ({why})"
                )))
            }
        };
        let text = |name: &str| body[name].as_str().unwrap_or_default().to_owned();
        Ok(Some(PermitDecision {
            page: need.page,
            rule: need.rule.to_owned(),
            space_id: wanted.space_id.clone(),
            space_name: text("space_name"),
            verdict: Verdict::parse(body["decision"].as_str().unwrap_or("no")),
            reason: text("reason"),
            version: text("version"),
            from: serde_json::from_value::<Vec<CarriedFrom>>(body["from"].clone())
                .unwrap_or_default(),
            kept: body["kept"].as_bool().unwrap_or(false),
        }))
    }

    /// Why the server held a request back that the permit had let through. It knows something the permit doesn't, so
    /// the permit is read again too.
    pub(super) fn held_back(
        &self,
        spec: &crate::tools::ActionSpec,
        arguments: &Value,
        said: &Value,
    ) -> Option<PermitDecision> {
        let need = need_of(spec.domain, spec.action, arguments)?;
        let verdict = match said["code"].as_str()? {
            "approval_required" => Verdict::Ask,
            "document_refused" => Verdict::No,
            _ => return None,
        };
        if let Some(control) = self.control_opt() {
            control.permits().changed(None);
        }
        Some(PermitDecision {
            page: need.page,
            rule: need.rule.to_owned(),
            space_id: if need.page.is_space() {
                str_arg(arguments, "spaceId")
            } else {
                String::new()
            },
            space_name: said["space_name"].as_str().unwrap_or_default().to_owned(),
            verdict,
            reason: said["reason"].as_str().unwrap_or_default().to_owned(),
            version: String::new(),
            from: serde_json::from_value(said["from"].clone()).unwrap_or_default(),
            kept: false,
        })
    }
}

#[cfg(test)]
#[path = "mcp_permit_tests.rs"]
mod tests;
