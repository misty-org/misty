//! Clicking and writing on a chat's page.

use std::time::Instant;

use misty_cef::bot_click_lock::ClickTarget;
use serde_json::{json, Value};
use tauri::AppHandle;

use super::{about, check, open::sign_in_at, pages, ready, with, Step, CLOSED};
use crate::agents::run_control::tool_policy::RunFacts;
use crate::browser::agent_pages::page::AgentPage;
use crate::browser::agent_pages::page_agent::act::{acting_run, Hand, Pays};
use crate::browser::bot_pages::{act::Touch, blocked, sign_in};

/// Where a chat's agent may be, for one step on one of its pages.
struct ChatHand<'a> {
    step: &'a Step,
    tab: &'a str,
    facts: RunFacts,
}

impl Hand for ChatHand<'_> {
    fn facts(&self) -> &RunFacts {
        &self.facts
    }

    fn pays(&self) -> Pays<'_> {
        self.step.line.as_ref().map_or(Pays::Asks, Pays::Within)
    }

    fn may(&self, view: &AgentPage, _targets: &[ClickTarget]) -> Result<(), String> {
        super::refuse_while_taken(self.step)?;
        let url = view.url().map_err(|_| CLOSED.to_owned())?;
        blocked(&url).map_or(Ok(()), Err)
    }

    fn touches(&self, _view: &AgentPage, _targets: &[ClickTarget]) -> Result<(), String> {
        if let Some(page) = pages().get_mut(self.tab) {
            page.clicked = Some(Instant::now());
        }
        Ok(())
    }
}

/// Does one step to what a page shows.
pub(super) async fn touch(app: &AppHandle, step: &Step, what: Touch) -> Result<Value, String> {
    let facts = acting_run(app, &step.run_id, &step.account).await?;
    let (tab, view) = match ready(app, step).await? {
        (tab, Ok(view)) => (tab, view),
        (_, Err(answer)) => return Ok(answer),
    };
    let hand = ChatHand {
        step,
        tab: &tab,
        facts,
    };
    let done = what.done(&view, &hand, &step.arguments).await?;
    match check(step, &tab, &view).await {
        Ok(None) => Ok(with(about(&tab, &view), done)),
        Ok(Some(answer)) => Ok(answer),
        Err(why) if why == sign_in::STILL_LOADING => {
            let url = sign_in_at(&tab, &view)?["url"].clone();
            let page =
                json!({ "tabId": tab, "url": url, "title": "", "message": why, "loading": true });
            Ok(with(page, done))
        }
        Err(why) => Err(why),
    }
}
