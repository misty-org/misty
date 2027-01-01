//! What an agent does on a web page beyond opening, reading, clicking and typing.
//!
//! A chat's pages start signed out, but the owner can take one over and sign in on it. What would show that sign-in
//! (cookies, stored values, bodies of requests) is given whole only for pages this computer serves itself, and by
//! name only for every other website. A script of the agent's own runs freely on local pages, and after a yes elsewhere.

use serde_json::{json, Value};

use super::row;
use crate::tools::action_id::ActionId;
use crate::tools::catalog::{ActionExecution, ActionHome, ActionSpec, ReadSensitivity::Outside};
use crate::tools::page_keys;

steps! {
    /// Every `browser.*` step of `more`, carried out in Misty's own browser.
    PageStep {
        Pages => ("browser", "pages"),
        Show => ("browser", "show"),
        Goto => ("browser", "goto"),
        Back => ("browser", "back"),
        Forward => ("browser", "forward"),
        Reload => ("browser", "reload"),
        DoubleClick => ("browser", "double_click"),
        RightClick => ("browser", "right_click"),
        Hover => ("browser", "hover"),
        Focus => ("browser", "focus"),
        Check => ("browser", "check"),
        Uncheck => ("browser", "uncheck"),
        Select => ("browser", "select"),
        Clear => ("browser", "clear"),
        SelectAll => ("browser", "select_all"),
        Press => ("browser", "press"),
        InsertText => ("browser", "insert_text"),
        ScrollTo => ("browser", "scroll_to"),
        Drag => ("browser", "drag"),
        Mouse => ("browser", "mouse"),
        Get => ("browser", "get"),
        Is => ("browser", "is"),
        Highlight => ("browser", "highlight"),
        Upload => ("browser", "upload"),
        Download => ("browser", "download"),
        Dialog => ("browser", "dialog"),
        Console => ("browser", "console"),
        Network => ("browser", "network"),
        Intercept => ("browser", "intercept"),
        Cookies => ("browser", "cookies"),
        Storage => ("browser", "storage"),
        Emulate => ("browser", "emulate"),
        Eval => ("browser", "eval"),
    }
}

const fn on_page(step: PageStep, title: &'static str, summary: &'static str) -> ActionSpec {
    let mut spec = row(
        ActionId::Page(step),
        step.names(),
        title,
        summary,
        ActionHome::Browser,
        ActionExecution::HostBrowser,
    );
    spec.read_sensitivity = Outside;
    spec
}

/// What points at something on a page, as `browser.click` takes it.
const AT: &[&str] = &["tabId", "selector", "label"];
const PAGE: &[&str] = &["tabId"];

pub(super) const SPECS: &[ActionSpec] = {
    use PageStep::*;
    &[
        on_page(Pages, "List open webpages", "List the webpages this chat has open, the one used last first, with their tabId and address. With `mine`, the tabs the owner has open themselves, signed in, where you can read, click and type too. Use those only for what needs their sign-in").looks(Outside).takes(&["mine"], &[]),
        on_page(Show, "Show webpage", "Show an open webpage to the owner: in the toolkit beside this chat, on the Browser page, or floating over Misty. Pages work the same without being shown, so do this only when they should look at it").takes(&["tabId", "place"], PAGE).repeats(),
        on_page(Goto, "Go to address", "Open another address in an open webpage, in place of what it shows").looks(Outside).takes(&["tabId", "url"], &["tabId", "url"]),
        on_page(Back, "Go back", "Go back one page in a webpage's history").looks(Outside).takes(PAGE, PAGE).for_bots(),
        on_page(Forward, "Go forward", "Go forward one page in a webpage's history").looks(Outside).takes(PAGE, PAGE).for_bots(),
        on_page(Reload, "Reload webpage", "Load a webpage again. With `force` nothing comes from the cache").looks(Outside).takes(&["tabId", "force"], PAGE).for_bots(),
        on_page(DoubleClick, "Double-click element", "Click twice on something, named the way browser_click takes it. The same steps are asked about first").takes(AT, PAGE).for_bots().reaches_others(),
        on_page(RightClick, "Right-click element", "Click with the right button on something, for a website's own menu").takes(AT, PAGE).for_bots().reaches_others(),
        on_page(Hover, "Point at element", "Hold the pointer over something without clicking, so that menus and hints open").takes(AT, PAGE).for_bots(),
        on_page(Focus, "Focus element", "Put the keyboard focus on a field or a control").takes(AT, PAGE).for_bots(),
        on_page(Check, "Tick box", "Tick a checkbox, a radio button or a switch. One that is ticked stays so").takes(AT, PAGE).repeats().for_bots().reaches_others(),
        on_page(Uncheck, "Untick box", "Take the tick out of a checkbox or a switch. One without a tick stays so").takes(AT, PAGE).repeats().for_bots().reaches_others(),
        on_page(Select, "Choose from list", "Choose an option in a list by what it says").takes(&["tabId", "selector", "label", "text"], &["tabId", "text"]).repeats().for_bots().reaches_others(),
        on_page(Clear, "Empty field", "Take out everything a field holds").takes(AT, PAGE).repeats().for_bots(),
        on_page(SelectAll, "Select field's text", "Select everything a field holds").takes(AT, PAGE).repeats().for_bots(),
        on_page(Press, "Press key", "Press one key on a webpage, where the focus is or in the field you name. Enter in a form counts as sending it").takes(&["tabId", "selector", "label", "key"], &["tabId", "key"]).for_bots().reaches_others(),
        on_page(InsertText, "Insert text", "Put text where the cursor is, beside what is there already. browser_type replaces it instead").takes(&["tabId", "text"], &["tabId", "text"]).for_bots().reaches_others(),
        on_page(ScrollTo, "Scroll to element", "Bring something on a webpage into view").looks(Outside).takes(AT, PAGE).for_bots(),
        on_page(Drag, "Drag element", "Drag something on a webpage onto something else, both named by a ref or a CSS selector").takes(&["tabId", "selector", "toSelector"], &["tabId", "selector", "toSelector"]).reaches_others(),
        on_page(Mouse, "Use the mouse", "Move, press, release, click or turn the wheel at a point, for a canvas or a map that has no elements to name. Points are in the page's own pixels, whose size browser_visual gives as `view`").takes(&["tabId", "op", "x", "y", "button", "deltaX", "deltaY"], &["tabId", "op"]).reaches_others(),
        on_page(Get, "Get from webpage", "Get one thing exactly: the page's address or title, or the text, HTML, value, attribute, number, place or styles of what a selector names").looks(Outside).takes(&["tabId", "what", "selector", "name"], &["tabId", "what"]).for_bots(),
        on_page(Is, "Check element", "Say whether something is visible, enabled, ticked or focused").looks(Outside).takes(&["tabId", "selector", "label", "state"], &["tabId", "state"]).for_bots(),
        on_page(Highlight, "Highlight element", "Draw a frame around something for a few seconds, to show the owner which one you mean").takes(AT, PAGE).repeats(),
        on_page(Upload, "Upload file", "Choose files from this chat's folder in a file field of a webpage. Misty asks the owner first, unless this computer serves the page").takes(&["tabId", "selector", "label", "paths"], &["tabId", "paths"]).reaches_others(),
        on_page(Download, "Download file", "Click something that downloads a file, wait for it, and say where it was saved").takes(&["tabId", "selector", "label", "timeoutMs"], PAGE).reaches_others(),
        on_page(Dialog, "Answer page's next question", "Say how the next alert, question or prompt a webpage opens is answered. Misty says no to each one otherwise. Saying yes outside local pages is shown to the owner first").takes(&["tabId", "op", "text"], &["tabId", "op"]),
        on_page(Console, "Read webpage console", "Read what a webpage wrote to its console, and its errors. Recording starts with the first call or with browser_open, whichever came first").looks(Outside).takes(&["tabId", "query", "limit", "level"], PAGE),
        on_page(Network, "Read webpage requests", "List what a webpage requested, with status, type, size and time, or show one request by requestId. Headers that sign someone in are left out, and bodies come only from pages this computer serves").looks(Outside).takes(&["tabId", "query", "requestId", "limit"], PAGE),
        on_page(Intercept, "Stop or answer requests", "Block the requests of a webpage that fit patterns, or answer them yourself, to try out errors and empty answers. `list` shows the rules and `clear` ends them").takes(&["tabId", "op", "patterns", "status", "content"], &["tabId", "op"]),
        on_page(Cookies, "Use webpage cookies", "List, set or delete a webpage's cookies. Values are given only for pages this computer serves").takes(&["tabId", "op", "name", "text", "domain", "path"], &["tabId", "op"]),
        on_page(Storage, "Use webpage storage", "List, get, set, delete or clear what a webpage keeps in local or session storage. Values are given only for pages this computer serves").takes(&["tabId", "op", "area", "name", "text"], &["tabId", "op"]),
        on_page(Emulate, "Emulate device", "Show a webpage as another screen or device would: size, scale, phone, dark mode, reduced motion, place, no network, extra headers. What you leave out stays, and `reset` ends all of it").takes(&["tabId", "device", "width", "height", "scale", "mobile", "colorScheme", "reducedMotion", "latitude", "longitude", "offline", "headers", "reset"], PAGE).repeats(),
        on_page(Eval, "Run script on webpage", "Run JavaScript on a webpage and give what it returns as JSON. On a page this computer serves it runs at once, on any other the owner is asked first. Read, find and get cover most of what a script is used for").takes(&["tabId", "script"], &["tabId", "script"]).reaches_others(),
    ]
};

fn one_of(values: &[&str]) -> Value {
    json!({ "type": "string", "enum": values })
}

fn said(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn flag(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn number(about: &str) -> Value {
    json!({ "type": "number", "description": about })
}

pub(super) fn field(step: PageStep, field: &str) -> Option<Value> {
    use PageStep as P;
    Some(match (step, field) {
        (P::Show, "place") => json!({
            "type": "string", "enum": ["chat", "browser", "float"],
            "description": "chat is the toolkit beside this chat, browser is the Browser page, and float is a small live picture over Misty. Left out, it is chat",
        }),
        (P::Pages, "mine") => flag("The owner's own tabs instead of this chat's pages"),
        (P::Reload, "force") => flag("Take nothing from the cache"),
        (P::Select, "text") => said("What the option says"),
        (P::InsertText, "text") => said("The text to put in"),
        (P::Press, "key") => json!({ "type": "string", "enum": page_keys::NAMES }),
        (P::Drag, "toSelector") => {
            said("Where to drop it: a ref from browser_snapshot, or a CSS selector")
        }
        (P::Mouse, "op") => one_of(&["move", "down", "up", "click", "wheel"]),
        (P::Mouse, "button") => one_of(&["left", "right", "middle"]),
        (P::Mouse, "x" | "y") => number("In pixels from the top left corner of the page's view"),
        (P::Mouse, "deltaX" | "deltaY") => {
            number("For wheel, in pixels. Above zero goes right and down")
        }
        (P::Get, "what") => one_of(&[
            "url",
            "title",
            "text",
            "html",
            "value",
            "attribute",
            "count",
            "box",
            "styles",
        ]),
        (P::Get, "name") => {
            said("Which attribute, or which style. Left out, styles gives the usual ones")
        }
        (P::Is, "state") => one_of(&["visible", "enabled", "checked", "focused"]),
        (P::Upload, "paths") => json!({
            "type": "array", "minItems": 1, "maxItems": 20, "items": { "type": "string" },
            "description": "Files inside this chat's folder",
        }),
        (P::Dialog, "op") => one_of(&["accept", "dismiss"]),
        (P::Dialog, "text") => said("What to write in a prompt"),
        (P::Console, "level") => one_of(&["error", "warning", "info", "log", "debug"]),
        (P::Console | P::Network, "query") => said("Only what holds these words"),
        (P::Network, "requestId") => said("From browser_network, to see that one request whole"),
        (P::Intercept, "op") => one_of(&["block", "answer", "list", "clear"]),
        (P::Intercept, "patterns") => json!({
            "type": "array", "minItems": 1, "maxItems": 20, "items": { "type": "string" },
            "description": "Addresses, where * stands for anything, such as */api/users*",
        }),
        (P::Intercept, "status") => {
            json!({ "type": "integer", "minimum": 100, "maximum": 599, "description": "For answer. Left out, 200" })
        }
        (P::Intercept, "content") => said("For answer: the body. JSON is told apart by itself"),
        (P::Cookies, "op") => one_of(&["list", "set", "delete", "clear"]),
        (P::Storage, "op") => one_of(&["list", "get", "set", "delete", "clear"]),
        (P::Cookies | P::Storage, "text") => said("The value to set"),
        (P::Storage, "area") => one_of(&["local", "session"]),
        (P::Emulate, "device") => one_of(crate::tools::page_keys::DEVICES),
        (P::Emulate, "width" | "height") => {
            json!({ "type": "integer", "minimum": 200, "maximum": 4000 })
        }
        (P::Emulate, "scale") => json!({ "type": "number", "minimum": 0.5, "maximum": 4 }),
        (P::Emulate, "mobile") => flag("Act as a phone, with touch and its own layout width"),
        (P::Emulate, "colorScheme") => one_of(&["light", "dark"]),
        (P::Emulate, "reducedMotion") => flag("Ask websites for less movement"),
        (P::Emulate, "latitude" | "longitude") => number("In degrees. Both belong together"),
        (P::Emulate, "offline") => flag("Act as if there were no network"),
        (P::Emulate, "headers") => json!({
            "type": "object", "additionalProperties": { "type": "string" },
            "description": "Extra headers on every request. None that signs someone in",
        }),
        (P::Emulate, "reset") => {
            flag("End everything set here before, and then set what else is given")
        }
        (P::Eval, "script") => {
            said("The body of an async function: use return to give something back")
        }
        _ => return None,
    })
}
