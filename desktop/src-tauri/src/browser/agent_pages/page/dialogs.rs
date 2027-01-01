//! The dialogs an agent's pages open. A page does nothing until its dialog is answered, so each is answered
//! at once: leaving a page is accepted, and everything a page asks is declined, unless the agent said before how
//! the next one is answered.

use super::AgentPage;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};
use tauri::AppHandle;

use crate::agents::run_control::auto_judge::talks_of_paying;
use crate::agents::run_control::tool_policy::RunFacts;
use crate::browser::agent_pages::page_agent::act;

/// What each page asked last, for the answer of the step that led to it.
static ASKED: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);

fn asked() -> MutexGuard<'static, HashMap<String, String>> {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How a page's next dialog is answered. It counts once.
#[derive(Clone)]
pub(in crate::browser) struct Next {
    pub(in crate::browser) accept: bool,
    pub(in crate::browser) text: Option<String>,
    /// Who is asked before a yes. Nobody on a page this computer serves.
    pub(in crate::browser) asks: Option<RunFacts>,
}

static NEXT: LazyLock<Mutex<HashMap<String, Next>>> = LazyLock::new(Mutex::default);

fn next() -> MutexGuard<'static, HashMap<String, Next>> {
    NEXT.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(in crate::browser) fn expect(id: &str, answer: Next) {
    next().insert(id.to_owned(), answer);
}

pub(crate) fn answer(app: &AppHandle, id: &str) {
    let Ok(page) = AgentPage::open(app, id) else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let Some(dialog) = page.held_dialog().await else {
            return;
        };
        let leaving = dialog["kind"] == "beforeunload";
        if leaving {
            page.answer_dialog(true, None).await;
            return;
        }
        let words: String = dialog["message"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(300)
            .collect();
        let next = next().remove(page.id());
        let yes = match &next {
            // A purchase is agreed to on the page, where its total can be read, and never in a box like this.
            Some(Next { asks: Some(_), .. }) if talks_of_paying(&words) => false,
            Some(Next {
                accept: true,
                asks: Some(facts),
                ..
            }) => act::agree_to(
                &page,
                facts,
                crate::browser::agent_pages::action_confirm::OTHER_KIND,
                &format!("yes to “{words}”"),
            )
            .await
            .is_ok(),
            Some(next) => next.accept,
            None => false,
        };
        let said = if yes { "yes" } else { "no" };
        asked().insert(
            page.id().to_owned(),
            format!("The page asked “{words}”, and Misty said {said} to it."),
        );
        page.answer_dialog(yes, next.and_then(|next| next.text))
            .await;
    });
}

/// Says what the page asked since the last time, and how that was answered.
pub(in crate::browser) fn take(id: &str) -> Option<String> {
    asked().remove(id)
}

pub(super) fn forget(id: &str) {
    asked().remove(id);
    next().remove(id);
}
