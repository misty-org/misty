//! Buddy works the screen without asking about every click. This is what stops it: a press on a button that pays, buys,
//! sends, publishes or deletes, by the name the app itself gives that button, and Return in a field that sends a message.
//! All of it is asked about each time, in every mode. What a payment comes to can't be read from an app, so no limit
//! covers one here.
//!
//! A button without a name can't be told apart, so it is pressed like any other.

use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::Value;

use super::{ax, driver};

/// There is one pointer. An agent keeps the screen until it has done nothing there for this long.
const KEEPS_SCREEN: Duration = Duration::from_secs(30);

fn takes(holder: &mut Option<(String, Instant)>, run: &str, now: Instant) -> bool {
    let busy = holder
        .as_ref()
        .is_some_and(|(other, last)| other != run && now.duration_since(*last) < KEEPS_SCREEN);
    if !busy {
        *holder = Some((run.to_owned(), now));
    }
    !busy
}

/// Gives a run the screen, unless another one is using it.
pub(super) fn takes_screen(run: &str) -> bool {
    static HOLDER: Mutex<Option<(String, Instant)>> = Mutex::new(None);
    let mut holder = HOLDER.lock().unwrap_or_else(PoisonError::into_inner);
    takes(&mut holder, run, Instant::now())
}

/// Longer than this is text on a page, not the name of a button.
const LONGEST_NAME: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Stop {
    pub(super) kind: &'static str,
    pub(super) what: String,
}

impl Stop {
    /// Why a step inside a sequence didn't happen. Nobody can be asked halfway through one.
    pub(super) fn in_sequence(&self) -> String {
        format!(
            "This step would {}, which the person is asked about first. Send it as a call of its own.",
            self.what
        )
    }
}

fn rules() -> &'static [(&'static str, Regex)] {
    static RULES: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    RULES.get_or_init(|| {
        [
            ("payment", r"(?i)\b(pay|place (your |my |the )?order|complete (your |my |the )?(order|purchase)|confirm (and pay|payment|purchase|order)|send money|transfer( money| funds)?|donate)\b"),
            // The question has no words of its own for buying, so it shows the button.
            ("action", r"(?i)\b(buy|purchase|order now|check ?out|subscribe|start (free |your )?trial)\b"),
            ("delete", r"(?i)\b(delete|erase|empty (the )?(trash|bin|recycle bin)|remove|discard|uninstall|don.t save)\b"),
            ("send", r"(?i)\b(send|submit|invite)\b"),
            ("publish", r"(?i)\b(post|publish|tweet|share now|go live)\b"),
            ("account", r"(?i)\b((change|reset|update) password|(close|deactivate) account|sign out|log ?out)\b"),
        ]
        .into_iter()
        .map(|(kind, words)| (kind, Regex::new(words).expect("a fixed pattern")))
        .collect()
    })
}

fn stop_for_name(name: &str) -> Option<Stop> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > LONGEST_NAME {
        return None;
    }
    let (kind, _) = rules().iter().find(|(_, words)| words.is_match(name))?;
    Some(Stop {
        kind,
        what: format!("press “{name}”"),
    })
}

fn stop_for_return(field: &str) -> Option<Stop> {
    static MESSAGE: OnceLock<Regex> = OnceLock::new();
    MESSAGE
        .get_or_init(|| {
            Regex::new(r"(?i)\b(i?message|reply|comment|chat|tweet|post)\b")
                .expect("a fixed pattern")
        })
        .is_match(field)
        .then(|| Stop {
            kind: "send",
            what: format!(
                "press Return in “{}”",
                field.chars().take(LONGEST_NAME).collect::<String>()
            ),
        })
}

fn is_return(chord: &str) -> bool {
    matches!(
        chord.trim().to_ascii_lowercase().as_str(),
        "return" | "enter"
    )
}

/// A click at a point of the latest screenshot, or where the pointer is.
pub(super) fn at(point: Option<(f64, f64)>, display: Option<u32>) -> Option<Stop> {
    let (x, y) = match point {
        Some((x, y)) => driver::frame_point_to_logical(x, y, display),
        None => driver::current_pointer_location(),
    }?;
    stop_for_name(&ax::name_at_point(f64::from(x), f64::from(y))?)
}

pub(super) fn key(chord: &str) -> Option<Stop> {
    is_return(chord)
        .then(ax::focused_field)
        .flatten()
        .and_then(|field| stop_for_return(&field))
}

/// What stops one of the `computer` tools. The steps of a sequence are looked at as they come.
pub(super) fn check(tool: &str, input: &Value) -> Option<Stop> {
    match tool {
        "computer.left_click" | "computer.double_click" => {
            let display = input["display_id"]
                .as_u64()
                .and_then(|id| u32::try_from(id).ok());
            at(input["x"].as_f64().zip(input["y"].as_f64()), display)
        }
        "computer.press_element" => {
            let element = usize::try_from(input["ref"].as_u64()?).ok()?;
            stop_for_name(&ax::name_of(input["state"].as_str()?, element)?)
        }
        "computer.press_key" => key(input["key"].as_str()?),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(name: &str) -> Option<&'static str> {
        stop_for_name(name).map(|stop| stop.kind)
    }

    #[test]
    fn only_a_button_that_does_something_for_good_stops() {
        for (name, expected) in [
            ("Pay $20", "payment"),
            ("Place your order", "payment"),
            ("Buy Now", "action"),
            ("Delete", "delete"),
            ("Don’t Save", "delete"),
            ("Send", "send"),
            ("Publish", "publish"),
            ("Log out", "account"),
        ] {
            assert_eq!(kind(name), Some(expected), "{name}");
        }
        for name in [
            "Open", "Next", "Search", "Posts", "Sender", "Save", "Cancel", "Play", "",
        ] {
            assert_eq!(kind(name), None, "{name}");
        }
        let article = "How to delete a file you no longer need, and what to do when it comes back";
        assert_eq!(kind(article), None);
    }

    #[test]
    fn two_agents_never_use_the_screen_at_once() {
        let mut holder = None;
        let start = Instant::now();
        let later = |seconds| start + Duration::from_secs(seconds);
        assert!(takes(&mut holder, "a", start));
        assert!(!takes(&mut holder, "b", later(20)));
        assert!(takes(&mut holder, "a", later(25)));
        assert!(!takes(&mut holder, "b", later(50)));
        assert!(takes(&mut holder, "b", later(56)));
        assert!(!takes(&mut holder, "a", later(57)));
    }

    #[test]
    fn return_stops_only_where_it_sends_a_message() {
        assert!(stop_for_return("Message to general").is_some());
        assert!(stop_for_return("iMessage").is_some());
        assert!(stop_for_return("Search or enter website name").is_none());
        assert!(is_return("Enter") && !is_return("cmd+enter"));
    }
}
