//! What the background program asks of the app: a step in an agent's browser, a tool only the app has, or a signature.
//! It has checked each one against the permissions, and the owner's answer, before it asks.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, PoisonError};

use misty_core::protocol::agent_runs::{self, AppAsk};
use misty_core::protocol::ClientMessage;
use tokio::sync::oneshot;

use crate::agents::run_control::local_tools::host_tools;
use crate::browser::{
    bot_pages::{self, MOST_PICTURE},
    chat_pages,
};

const REMEMBERED: usize = 256;
/// The answer goes back as one message, which may hold 2 MB.
const MOST_ANSWER: usize = 1_900_000;

/// The asks that came lately, and what is being carried out now. One lock holds both, so an ask is either never begun
/// after it was taken back, or ended.
#[derive(Default)]
struct Asks {
    seen: VecDeque<String>,
    running: HashMap<String, oneshot::Sender<()>>,
}

impl Asks {
    fn first_time(&mut self, id: &str) -> bool {
        if self.seen.iter().any(|old| old == id) {
            return false;
        }
        if self.seen.len() == REMEMBERED {
            self.seen.pop_front();
        }
        self.seen.push_back(id.to_owned());
        true
    }

    /// Takes an ask on, unless it was carried out before or taken back. What comes back is told when it ends early.
    fn begin(&mut self, id: &str) -> Option<oneshot::Receiver<()>> {
        if !self.first_time(id) {
            return None;
        }
        let (withdraw, withdrawn) = oneshot::channel();
        self.running.insert(id.to_owned(), withdraw);
        Some(withdrawn)
    }

    /// Ends an ask that is being carried out. One that comes later is then never begun.
    fn withdraw(&mut self, id: &str) {
        if self.first_time(id) {
            return;
        }
        if let Some(withdraw) = self.running.remove(id) {
            let _ = withdraw.send(());
        }
    }
}

fn asks<T>(change: impl FnOnce(&mut Asks) -> T) -> T {
    static ASKS: Mutex<Option<Asks>> = Mutex::new(None);
    let mut asks = ASKS.lock().unwrap_or_else(PoisonError::into_inner);
    change(asks.get_or_insert_default())
}

/// Does `work` unless it is taken back first. It is then dropped where it is: its question closes, so a late yes finds
/// nothing, and the window is told to stop.
async fn unless_withdrawn<T>(
    id: &str,
    withdrawn: oneshot::Receiver<()>,
    work: impl std::future::Future<Output = T>,
) -> Option<T> {
    let result = tokio::select! {
        biased;
        Ok(()) = withdrawn => None,
        result = work => Some(result),
    };
    asks(|asks| asks.running.remove(id));
    result
}

pub(super) async fn answer(id: String, ask: String) {
    let result = if let Ok(AppAsk::Withdraw { id: earlier }) = agent_runs::read(&ask) {
        asks(|asks| asks.withdraw(&earlier));
        Ok("{}".to_owned())
    } else {
        let Some(withdrawn) = asks(|asks| asks.begin(&id)) else {
            return;
        };
        let Some(result) = unless_withdrawn(&id, withdrawn, carry_out(&ask)).await else {
            return;
        };
        fits(result)
    };
    let Ok(hub) = super::current() else {
        return;
    };
    if let Err(error) = hub
        .request(ClientMessage::AppCallAnswer { id, result })
        .await
    {
        eprintln!("What an agent asked of the app couldn't be answered: {error}");
    }
}

fn fits(result: Result<String, String>) -> Result<String, String> {
    result.and_then(|answer| {
        if answer.len() > MOST_ANSWER {
            return Err("The answer is too large. Ask for a smaller part of the page.".to_owned());
        }
        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&answer) {
            if let Some(b64) = parsed["image"]["data"].as_str() {
                if b64.len() > MOST_PICTURE {
                    return Err(
                        "The picture of this page is too large. Read the page instead.".to_owned(),
                    );
                }
            }
        }
        Ok(answer)
    })
}

fn account_of(ask: &AppAsk) -> &str {
    match ask {
        AppAsk::Browser { account, .. }
        | AppAsk::BrowserDone { account, .. }
        | AppAsk::SignCard { account, .. }
        | AppAsk::WindowTool { account, .. }
        | AppAsk::DesktopTool { account, .. } => account,
        AppAsk::Withdraw { .. } => "",
    }
}

async fn carry_out(ask: &str) -> Result<String, String> {
    let ask: AppAsk = agent_runs::read(ask)
        .map_err(|_| "This Misty is too old for that. Update Misty.".to_owned())?;
    if super::signed_account().as_deref() != Some(account_of(&ask)) {
        return Err("Misty is signed in to another account on this computer.".to_owned());
    }
    let app = crate::engines::runs::app().ok_or("Misty is still starting. Try again.")?;
    match ask {
        AppAsk::Browser {
            account,
            bot_id,
            job_id,
            action,
            arguments,
            sites,
            open_web,
            folder,
            chat,
            line,
        } => {
            let answer = if chat.is_empty() {
                let step = bot_pages::Step {
                    account,
                    bot_id,
                    job_id,
                    action,
                    arguments,
                    sites,
                    open_web,
                    folder,
                };
                bot_pages::run(&app, step).await
            } else {
                let step = chat_pages::Step {
                    account,
                    chat,
                    run_id: job_id,
                    action,
                    arguments,
                    folder,
                    // Without it nothing is bought unasked.
                    line: serde_json::from_value(line).ok(),
                };
                chat_pages::run(&app, step).await
            };
            answer.map(|answer| answer.to_string())
        }
        AppAsk::BrowserDone {
            account,
            bot_id,
            job_id,
        } => {
            // A chat's pages stay for its next message, so there is nothing to close when its run ends.
            bot_pages::done(&app, &account, &bot_id, &job_id).await;
            Ok("{}".to_owned())
        }
        AppAsk::SignCard {
            account,
            payload,
            version,
        } => crate::devices::agent_control_commands::sign_card_in_background(
            &account, &payload, version,
        )
        .await
        .map(|signed| agent_runs::write(&signed)),
        AppAsk::WindowTool {
            account,
            run_id,
            domain,
            action,
            arguments,
        } => {
            host_tools::call_window_tool(&app, &account, &run_id, &domain, &action, arguments).await
        }
        AppAsk::DesktopTool {
            run_id,
            tool,
            arguments,
            approved,
            ..
        } => host_tools::call_desktop_tool(&app, &run_id, &tool, arguments, approved).await,
        AppAsk::Withdraw { .. } => Ok("{}".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_is_carried_out_once() {
        let mut asks = Asks::default();
        assert!(asks.begin("one").is_some());
        assert!(asks.begin("one").is_none());
        assert!(asks.begin("two").is_some());
    }

    #[test]
    fn an_ask_taken_back_before_it_came_is_never_begun() {
        let mut asks = Asks::default();
        asks.withdraw("early");
        assert!(asks.begin("early").is_none());
        assert!(asks.running.is_empty());
    }

    #[tokio::test]
    async fn an_ask_taken_back_ends_where_it_is() {
        struct Card<'a>(&'a std::cell::Cell<bool>);
        impl Drop for Card<'_> {
            fn drop(&mut self) {
                self.0.set(true);
            }
        }
        let (closed, acted) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
        let (answer, waits) = oneshot::channel::<()>();
        let withdrawn = asks(|asks| asks.begin("taken-back")).unwrap();
        let work = async {
            let _card = Card(&closed);
            let _ = waits.await;
            acted.set(true);
        };
        let taken_back = async {
            tokio::task::yield_now().await;
            asks(|asks| asks.withdraw("taken-back"));
        };
        let ended = unless_withdrawn("taken-back", withdrawn, work);
        assert_eq!(tokio::join!(ended, taken_back).0, None);
        assert!(closed.get());
        // The owner's yes comes too late, so it finds nobody and does nothing.
        assert!(answer.send(()).is_err());
        assert!(!acted.get());
    }

    #[tokio::test]
    async fn taking_back_what_is_done_changes_nothing() {
        let withdrawn = asks(|asks| asks.begin("done")).unwrap();
        assert_eq!(
            unless_withdrawn("done", withdrawn, async { 1 }).await,
            Some(1)
        );
        asks(|asks| {
            asks.withdraw("done");
            assert!(!asks.running.contains_key("done"));
        });
    }

    #[test]
    fn an_answer_too_large_for_one_message_says_so() {
        assert_eq!(fits(Ok("{}".to_owned())), Ok("{}".to_owned()));
        assert!(fits(Ok("a".repeat(MOST_ANSWER + 1))).is_err());
        assert_eq!(fits(Err("why".to_owned())), Err("why".to_owned()));
    }

    #[test]
    fn every_ask_names_its_account() {
        let done = agent_runs::write(&AppAsk::BrowserDone {
            account: "acct_1".to_owned(),
            bot_id: "bot".to_owned(),
            job_id: "job".to_owned(),
        });
        let ask: AppAsk = agent_runs::read(&done).unwrap();
        assert_eq!(account_of(&ask), "acct_1");

        let win = agent_runs::write(&AppAsk::WindowTool {
            account: "acct_2".to_owned(),
            run_id: "run_1".to_owned(),
            domain: "theme".to_owned(),
            action: "get".to_owned(),
            arguments: serde_json::json!({}),
        });
        let ask_win: AppAsk = agent_runs::read(&win).unwrap();
        assert_eq!(account_of(&ask_win), "acct_2");
    }
}
