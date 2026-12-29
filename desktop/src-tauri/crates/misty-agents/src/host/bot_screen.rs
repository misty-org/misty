//! What a Bot may do on the screen of its own computer. Misty decides here, before anything reaches that computer: the
//! programs in it, and what they show, are never asked.

use misty_core::safety::names::{banned, is_sensitive_field, plain};
use misty_core::safety::sites;
use serde_json::{json, Value};

/// What the last look showed. The numbers a Bot uses lead only to this.
#[derive(Debug, Default)]
pub(crate) struct ScreenMemory {
    controls: Vec<Seen>,
    windows: Vec<Window>,
}

#[derive(Debug, Clone, PartialEq)]
struct Seen {
    /// The control as the helper names it.
    control: Value,
    role: String,
    name: String,
    in_browser: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Window {
    number: u64,
    pid: i64,
    browser: bool,
}

/// An action that may go on, and how it is written down.
#[derive(Debug, PartialEq)]
pub(crate) struct Allowed {
    pub act: Value,
    pub done: String,
}

const MOST_TYPED: usize = 5_000;
const MOST_STEPS: i64 = 20;
/// A drag that hardly moves is a click on whatever is there.
const SHORTEST_DRAG: f64 = 12.0;

fn window_of(said: &Value) -> Option<Window> {
    Some(Window {
        number: said["window"].as_u64()?,
        pid: said["pid"].as_i64()?,
        browser: said["browser"].as_bool().unwrap_or(true),
    })
}

fn shown_window(said: &Value) -> Value {
    json!({
        "window": said["window"],
        "title": said["title"],
        "program": said["program"],
        "browser": said["browser"],
    })
}

fn quoted(name: &str) -> String {
    let short: String = name.trim().chars().take(80).collect();
    format!("“{short}”")
}

/// Buttons and fields that no Bot uses, wherever they are.
fn refused_name(name: &str) -> Option<String> {
    if let Some(word) = banned(name) {
        return Some(format!(
            "Misty stopped this: {} looks like “{word}”, and Bots don't press that. Tell the owner what is left to do.",
            quoted(name)
        ));
    }
    is_sensitive_field(name).then(|| {
        format!(
            "{} asks for a password, a code or a number that Bots never fill in. Tell the owner what is left to do.",
            quoted(name)
        )
    })
}

fn is_password(role: &str) -> bool {
    plain(role).contains("password")
}

/// The page of a text editor has no name. In an app a Bot can write there; in the browser it could be anything a site asks for.
fn is_blank_page(role: &str, in_browser: bool) -> bool {
    !in_browser && matches!(plain(role).trim(), "text" | "entry" | "document text")
}

/// The keys a Bot may press in the browser. Nobody can say where a key goes there, so all others are refused: a letter
/// could be part of a card number, and Enter or Space could send a form.
fn harmless(key: &str, modifiers: &[&str]) -> bool {
    let key = key.to_ascii_lowercase();
    let moves = matches!(
        key.as_str(),
        "tab"
            | "escape"
            | "esc"
            | "up"
            | "down"
            | "left"
            | "right"
            | "home"
            | "end"
            | "pageup"
            | "pagedown"
            | "page_up"
            | "page_down"
            | "backspace"
            | "delete"
    );
    // Copying, searching in the page and the like. With alt, a page can give a letter to any of its buttons.
    let shortcut = modifiers == ["ctrl"]
        && matches!(
            key.as_str(),
            "a" | "c" | "f" | "l" | "r" | "t" | "w" | "z" | "0" | "-" | "="
        );
    moves || shortcut
}

/// The host and port of an address that the Bot's card lets its computer reach.
fn reachable(address: &str, hosts: &[String]) -> Result<String, String> {
    let url =
        url::Url::parse(address.trim()).map_err(|_| "This isn't a web address.".to_owned())?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(
            "Only http and https addresses open, without a name or a password in them.".into(),
        );
    }
    let Some(host) = url.host_str().map(str::to_ascii_lowercase) else {
        return Err("This address has no host.".into());
    };
    if sites::blocked(&host).is_some() {
        return Err(format!(
            "No Bot may reach {host}. Misty blocks banks, payments and trading for Bots."
        ));
    }
    let known = hosts.iter().any(|allowed| {
        let allowed = allowed.trim().to_ascii_lowercase();
        let with_port = url.port().map(|port| format!("{host}:{port}"));
        allowed == host || with_port.is_some_and(|with_port| allowed == with_port)
    });
    if !known {
        return Err(format!(
            "This Bot's own computer can't reach {host}. The owner can add it to the Bot's internet addresses, or use Misty's own browser with browser_open."
        ));
    }
    Ok(url.to_string())
}

impl ScreenMemory {
    /// Keeps what a look showed and says it with numbers.
    pub(crate) fn see(&mut self, said: &Value) -> Value {
        self.see_windows(said);
        let here = window_of(&said["window"]);
        let in_browser = here.is_some_and(|window| window.browser);
        self.controls = said["controls"]
            .as_array()
            .map(|all| {
                all.iter()
                    .map(|found| Seen {
                        control: found["control"].clone(),
                        role: found["control"]["role"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned(),
                        name: found["control"]["name"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned(),
                        in_browser,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let controls: Vec<Value> = said["controls"]
            .as_array()
            .into_iter()
            .flatten()
            .zip(&self.controls)
            .enumerate()
            // Nobody can say what one without a name does, so a Bot isn't offered it.
            .filter(|(_, (_, seen))| {
                !seen.name.trim().is_empty() || is_blank_page(&seen.role, seen.in_browser)
            })
            .map(|(at, (found, seen))| {
                let mut shown = json!({ "control": at + 1, "role": seen.role, "name": seen.name });
                if !is_password(&seen.role) && !found["value"].is_null() {
                    shown["value"] = found["value"].clone();
                }
                if found["works"] == json!(false) {
                    shown["off"] = json!(true);
                }
                if found["focused"] == json!(true) {
                    shown["focused"] = json!(true);
                }
                shown
            })
            .collect();
        let mut shown = self.shown_windows(said);
        if here.is_some() {
            shown["window"] = said["window"]["window"].clone();
        }
        shown["text"] = said["text"].clone();
        shown["controls"] = json!(controls);
        if said["more"] == json!(true) {
            shown["more"] = json!("There are more controls than this. Scroll, then look again.");
        }
        shown
    }

    /// Keeps which windows there are.
    pub(crate) fn see_windows(&mut self, said: &Value) {
        self.windows = said["windows"]
            .as_array()
            .map(|all| all.iter().filter_map(window_of).collect())
            .unwrap_or_default();
    }

    /// A window that an app just opened can be used right away.
    pub(crate) fn opened(&mut self, said: &Value) {
        if let Some(window) = window_of(said) {
            self.windows.retain(|known| known.number != window.number);
            self.windows.push(window);
        }
    }

    pub(crate) fn shown_windows(&self, said: &Value) -> Value {
        let windows: Vec<Value> = said["windows"]
            .as_array()
            .map(|all| all.iter().map(shown_window).collect())
            .unwrap_or_default();
        json!({ "windows": windows })
    }

    /// The numbers belong to a screen that has changed since.
    pub(crate) fn forget_controls(&mut self) {
        self.controls.clear();
    }

    fn control(&self, args: &Value) -> Result<&Seen, String> {
        let number = args["control"].as_u64().unwrap_or(0);
        usize::try_from(number)
            .ok()
            .and_then(|number| self.controls.get(number.checked_sub(1)?))
            .ok_or_else(|| {
                "There is no control with this number on the screen. Look with screen_look first."
                    .into()
            })
    }

    fn window(&self, args: &Value) -> Result<Window, String> {
        let number = args["window"].as_u64();
        self.windows
            .iter()
            .find(|window| Some(window.number) == number)
            .copied()
            .ok_or_else(|| {
                "There is no window with this number. See the open ones with screen_windows.".into()
            })
    }

    pub(crate) fn look(&self, args: &Value) -> Result<Value, String> {
        let mut act = json!({
            "kind": "look",
            "picture": args["picture"].as_bool().unwrap_or(false),
        });
        if !args["window"].is_null() {
            act["place"] = place(self.window(args)?);
        }
        Ok(act)
    }

    pub(crate) fn click(&self, args: &Value) -> Result<Allowed, String> {
        let seen = self.control(args)?;
        if seen.name.trim().is_empty() {
            return Err("This control has no name, so nobody can say what it does.".into());
        }
        if let Some(why) = refused_name(&seen.name) {
            return Err(why);
        }
        if is_password(&seen.role) {
            return Err("Bots never fill in a password.".into());
        }
        Ok(Allowed {
            act: json!({
                "kind": "click",
                "control": seen.control,
                "double": args["double"].as_bool().unwrap_or(false),
            }),
            done: format!("Clicked {}", quoted(&seen.name)),
        })
    }

    pub(crate) fn type_text(&self, args: &Value) -> Result<Allowed, String> {
        let seen = self.control(args)?;
        let text = args["text"].as_str().unwrap_or_default();
        if text.is_empty() {
            return Err("There is no text to type.".into());
        }
        if text.chars().count() > MOST_TYPED {
            return Err(format!("Type at most {MOST_TYPED} letters at once."));
        }
        let named = !seen.name.trim().is_empty();
        if !named && !is_blank_page(&seen.role, seen.in_browser) {
            return Err("This field has no name, so nobody can say what belongs in it.".into());
        }
        if is_password(&seen.role) || is_sensitive_field(&seen.name) {
            return Err(refused_name(&seen.name)
                .unwrap_or_else(|| "Bots never fill in a password.".to_owned()));
        }
        if text
            .chars()
            .any(|letter| letter.is_control() && !matches!(letter, '\n' | '\t'))
        {
            return Err("The text has letters in it that are keys, not text.".into());
        }
        if seen.in_browser && text.contains(['\n', '\r', '\t']) {
            return Err(
                "A new line in the browser can send a form, and a tab goes on to another field. Type the text without them."
                    .into(),
            );
        }
        Ok(Allowed {
            act: json!({ "kind": "type", "control": seen.control, "text": text }),
            // What was typed can be private, and the report leaves this computer.
            done: if named {
                format!("Typed into {}", quoted(&seen.name))
            } else {
                "Typed into an app".into()
            },
        })
    }

    pub(crate) fn key(&self, args: &Value) -> Result<Allowed, String> {
        let window = self.window(args)?;
        let key = args["key"].as_str().unwrap_or_default();
        if key.is_empty() || key.len() > 20 {
            return Err("Name one key, such as Tab or Escape.".into());
        }
        let modifiers: Vec<&str> = args["modifiers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if modifiers
            .iter()
            .any(|name| !matches!(*name, "ctrl" | "alt" | "shift"))
        {
            return Err("Only ctrl, alt and shift go with a key.".into());
        }
        if window.browser && !harmless(key, &modifiers) {
            return Err(
                "In the browser only keys that move around work, because others can fill in or send a form. Type into a control by its number, click one, or open an address with screen_open."
                    .into(),
            );
        }
        let mut words = modifiers.clone();
        words.push(key);
        Ok(Allowed {
            act: json!({
                "kind": "key", "place": place(window), "key": key, "modifiers": modifiers,
            }),
            done: format!("Pressed {}", words.join("+")),
        })
    }

    pub(crate) fn scroll(&self, args: &Value) -> Result<Allowed, String> {
        let window = self.window(args)?;
        let direction = args["direction"].as_str().unwrap_or_default();
        if !matches!(direction, "up" | "down" | "left" | "right") {
            return Err("Scroll up, down, left or right.".into());
        }
        let amount = args["amount"].as_i64().unwrap_or(3).clamp(1, MOST_STEPS);
        Ok(Allowed {
            act: json!({
                "kind": "scroll", "place": place(window), "direction": direction, "amount": amount,
            }),
            done: format!("Scrolled {direction}"),
        })
    }

    pub(crate) fn drag(&self, args: &Value) -> Result<Allowed, String> {
        let window = self.window(args)?;
        if window.browser {
            return Err(
                "Dragging in the browser would press on a point nobody can name. Use its controls instead."
                    .into(),
            );
        }
        let point = |name: &str| -> Result<[f64; 2], String> {
            let at = |index: usize| {
                args[name][index]
                    .as_f64()
                    .filter(|at| (0.0..=10_000.0).contains(at))
            };
            match (at(0), at(1)) {
                (Some(left), Some(top)) => Ok([left, top]),
                _ => Err(format!("`{name}` has to be a point in the window.")),
            }
        };
        let (from, to) = (point("from")?, point("to")?);
        if (from[0] - to[0]).hypot(from[1] - to[1]) < SHORTEST_DRAG {
            return Err("This drag is too short. To click, use a control's number.".into());
        }
        Ok(Allowed {
            act: json!({ "kind": "drag", "place": place(window), "from": from, "to": to }),
            done: "Dragged in a window".into(),
        })
    }

    pub(crate) fn open(args: &Value, hosts: &[String]) -> Result<Allowed, String> {
        let app = args["app"].as_str().unwrap_or_default().trim();
        let address = args["address"].as_str().unwrap_or_default().trim();
        if !address.is_empty() {
            let address = reachable(address, hosts)?;
            let shown = url::Url::parse(&address)
                .ok()
                .and_then(|url| url.host_str().map(str::to_owned))
                .unwrap_or_default();
            return Ok(Allowed {
                act: json!({ "kind": "open", "app": "chromium", "address": address }),
                done: format!("Opened {shown} on the Bot's own computer"),
            });
        }
        // It is a name to find an app by, never a command or a path.
        let named = !app.is_empty()
            && app.len() <= 80
            && app
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
            && !app.starts_with(['-', '.']);
        if !named {
            return Err("Name an app, or give a web address.".into());
        }
        Ok(Allowed {
            act: json!({ "kind": "open", "app": app }),
            done: format!("Opened {app} on the Bot's own computer"),
        })
    }
}

fn place(window: Window) -> Value {
    json!({ "window": window.number, "pid": window.pid })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looked(browser: bool) -> ScreenMemory {
        let window =
            json!({ "window": 7, "pid": 70, "title": "A", "program": "a", "browser": browser });
        let control = |role: &str, name: &str| {
            json!({
                "control": { "window": 7, "pid": 70, "role": role, "name": name, "nth": 0 },
                "value": "old", "works": true, "focused": false,
            })
        };
        let mut memory = ScreenMemory::default();
        let shown = memory.see(&json!({
            "windows": [window], "window": window, "text": "Hello", "more": false,
            "controls": [
                control("push button", "Save"),
                control("push button", "Send"),
                control("push button", ""),
                control("entry", "Title"),
                control("password text", "Secret"),
                control("entry", "Card number"),
                control("text", ""),
            ],
        }));
        let numbers: Vec<u64> = shown["controls"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|control| control["control"].as_u64())
            .collect();
        let mut offered = vec![1, 2, 4, 5, 6];
        if !browser {
            offered.push(7);
        }
        assert_eq!(numbers, offered, "a button without a name isn't offered");
        assert!(shown["controls"][3]["value"].is_null());
        assert_eq!(shown["window"], json!(7));
        memory
    }

    #[test]
    fn only_a_control_with_a_harmless_name_is_clicked() {
        let screen = looked(false);
        let click = |number: u64| screen.click(&json!({ "control": number }));
        let saved = click(1).unwrap();
        assert_eq!(saved.act["control"]["name"], "Save");
        assert_eq!(saved.done, "Clicked “Save”");
        for wrong in [0, 2, 3, 5, 6, 99] {
            assert!(click(wrong).is_err(), "{wrong}");
        }
        let mut old = looked(false);
        old.forget_controls();
        assert!(old.click(&json!({ "control": 1 })).is_err());
    }

    #[test]
    fn a_bot_types_no_passwords_and_sends_no_forms() {
        let typed = |browser: bool, number: u64, text: &str| {
            looked(browser).type_text(&json!({ "control": number, "text": text }))
        };
        let done = typed(true, 4, "My secret plan").unwrap();
        assert!(!done.done.contains("secret"), "what was typed stays here");
        assert!(typed(true, 5, "x").is_err());
        assert!(typed(true, 6, "4242").is_err());
        assert!(typed(true, 4, "a\n").is_err());
        assert!(typed(true, 4, "Ann\t4242").is_err());
        assert!(typed(false, 4, "a\nb").is_ok());
        assert!(typed(false, 4, "\u{1b}[A").is_err());
        assert!(typed(false, 4, "").is_err());
        assert!(typed(false, 7, "Dear Ana").is_ok(), "an editor's page");
        assert!(typed(true, 7, "4242").is_err());
        assert!(typed(false, 3, "x").is_err());
    }

    #[test]
    fn enter_and_space_are_kept_from_the_browser() {
        let press = |browser: bool, key: &str| {
            looked(browser).key(&json!({ "window": 7, "key": key, "modifiers": ["ctrl"] }))
        };
        for key in [
            "Enter",
            "return",
            "KP_Enter",
            "ISO_Enter",
            "KP_Space",
            "Linefeed",
            "shift+Return",
            "space",
            " ",
            "v",
        ] {
            assert!(press(true, key).is_err(), "{key}");
        }
        // Letter by letter it would fill in a field that typing is refused for.
        let letter = json!({ "window": 7, "key": "4" });
        assert!(looked(true).key(&letter).is_err());
        assert!(looked(false).key(&letter).is_ok());
        let mut opened = ScreenMemory::default();
        opened.opened(&json!({ "window": 9, "pid": 90, "browser": false }));
        assert!(opened.key(&json!({ "window": 9, "key": "a" })).is_ok());
        assert!(press(true, "Tab").is_ok());
        assert_eq!(press(false, "Enter").unwrap().done, "Pressed ctrl+Enter");
        let other = json!({ "window": 8, "key": "Tab" });
        assert!(looked(false).key(&other).is_err());
        let held = json!({ "window": 7, "key": "Tab", "modifiers": ["super"] });
        assert!(looked(false).key(&held).is_err());
    }

    #[test]
    fn a_drag_is_never_a_click_and_never_in_the_browser() {
        let far = json!({ "window": 7, "from": [10, 10], "to": [200, 10] });
        let near = json!({ "window": 7, "from": [10, 10], "to": [12, 10] });
        assert!(looked(false).drag(&far).is_ok());
        assert!(looked(false).drag(&near).is_err());
        assert!(looked(true).drag(&far).is_err());
    }

    #[test]
    fn a_window_nobody_can_tell_counts_as_the_browser() {
        let mut memory = ScreenMemory::default();
        memory.see_windows(&json!({ "windows": [{ "window": 1, "pid": 2 }] }));
        assert!(memory.key(&json!({ "window": 1, "key": "Enter" })).is_err());
    }

    #[test]
    fn the_browser_opens_only_what_the_card_allows() {
        let hosts = ["docs.example".to_owned(), "local.example:8443".to_owned()];
        let open = |address: &str| ScreenMemory::open(&json!({ "address": address }), &hosts);
        assert!(open("https://docs.example/a?b=c").is_ok());
        assert!(open("https://local.example:8443/").is_ok());
        for wrong in [
            "https://other.example/",
            "file:///etc/passwd",
            "chrome://settings",
            "javascript:alert(1)",
            "https://me:word@docs.example/",
            "https://docs.example.evil.example/",
            "not an address",
        ] {
            assert!(open(wrong).is_err(), "{wrong}");
        }
        let bank = ["www.paypal.com".to_owned()];
        assert!(
            ScreenMemory::open(&json!({ "address": "https://www.paypal.com" }), &bank).is_err()
        );
        let app = |name: &str| ScreenMemory::open(&json!({ "app": name }), &[]);
        assert!(app("LibreOffice Writer").is_ok());
        for wrong in ["", "/bin/sh", "--help", "a; b", "../a"] {
            assert!(app(wrong).is_err(), "{wrong}");
        }
    }
}
