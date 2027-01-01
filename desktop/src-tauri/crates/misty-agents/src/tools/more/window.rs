//! What an agent does in Misty's own window: its tabs, panes, the toolkit beside a chat, windows and terminals.

use serde_json::{json, Value};

use super::row;
use crate::tools::action_id::ActionId;
use crate::tools::catalog::{ActionExecution, ActionHome, ActionSpec, ReadSensitivity};

steps! {
    /// Every step the open Misty window carries out itself (`window-tools/` in the desktop app).
    WindowStep {
        UpdateThread => ("build", "update_thread"),
        UpdateFolder => ("build", "update_folder"),
        RemoveFolder => ("build", "remove_folder"),
        Where => ("app", "where"),
        TabsList => ("tabs", "list"),
        TabsOpen => ("tabs", "open"),
        TabsShow => ("tabs", "show"),
        TabsClose => ("tabs", "close"),
        TabsReopen => ("tabs", "reopen"),
        TabsMove => ("tabs", "move"),
        PanesSplit => ("panes", "split"),
        PanesFocus => ("panes", "focus"),
        PanesResize => ("panes", "resize"),
        PanesClose => ("panes", "close"),
        ToolkitList => ("toolkit", "list"),
        ToolkitOpen => ("toolkit", "open"),
        ToolkitShow => ("toolkit", "show"),
        ToolkitClose => ("toolkit", "close"),
        ToolkitHide => ("toolkit", "hide"),
        WindowsList => ("windows", "list"),
        WindowsOpen => ("windows", "open"),
        WindowsFocus => ("windows", "focus"),
        TerminalsList => ("terminals", "list"),
        TerminalsCreate => ("terminals", "create"),
        TerminalsShow => ("terminals", "show"),
        TerminalsRead => ("terminals", "read"),
        TerminalsSend => ("terminals", "send"),
        TerminalsWait => ("terminals", "wait"),
        TerminalsRename => ("terminals", "rename"),
        TerminalsSplit => ("terminals", "split"),
        TerminalsClose => ("terminals", "close"),
        InboxList => ("inbox", "list"),
        InboxMarkRead => ("inbox", "mark_read"),
        InboxOpen => ("inbox", "open"),
        SearchOpen => ("app", "search"),
    }
}

const fn step(step: WindowStep, title: &'static str, summary: &'static str) -> ActionSpec {
    row(
        ActionId::WindowStep(step),
        step.names(),
        title,
        summary,
        ActionHome::Window,
        ActionExecution::Window,
    )
}

pub(super) const SPECS: &[ActionSpec] = {
    use ReadSensitivity::{Outside, Private};
    use WindowStep::*;
    &[
        step(UpdateThread, "Change thread", "Rename, pin, label, note or archive a Build thread. Archiving takes it off the list and keeps it").takes(&["threadId", "title", "pinned", "archived", "labels", "note"], &["threadId"]).repeats(),
        step(UpdateFolder, "Change folder", "Rename or pin a folder of Build, or say whether its new chats get a worktree of their own").takes(&["folderId", "name", "pinned", "worktrees"], &["folderId"]).repeats(),
        step(RemoveFolder, "Remove folder", "Take a folder and its list of threads out of Build. Its files stay on the computer").takes(&["folderId"], &["folderId"]).loses_for_good(),
        step(Where, "Say where the owner is", "Say which page, Space, chat and toolkit pane the owner has in front, whether a webpage is open on the Browser page or in the toolkit beside a chat, and which windows are open").looks(Private),
        step(TabsList, "List tabs", "List the tabs of a page of Misty, or of every page, with their panes and the ones closed last").looks(Private).takes(&["page"], &[]),
        step(TabsOpen, "Open tab", "Open a page of Misty, a chat or a task in a tab. It opens behind what the owner looks at, unless `show` is true").takes(&["page", "route", "show", "paneId"], &[]),
        step(TabsShow, "Show tab", "Bring a tab to the front").takes(&["tabId"], &["tabId"]).repeats(),
        step(TabsClose, "Close tab", "Close a tab. What it showed stays where it is kept, and a chat in it goes on working").takes(&["tabId"], &["tabId"]),
        step(TabsReopen, "Reopen tab", "Open a tab or a pane again that was closed").takes(&["index", "show"], &[]),
        step(TabsMove, "Move tab", "Move a tab to a pane, where it trades places with what is there, beside a pane as a new split, to another position in its row, or to a window of its own, or take the panes of a tab apart").takes(&["tabId", "to", "paneId", "direction", "index", "show"], &["tabId", "to"]),
        step(PanesSplit, "Split pane", "Split a pane, and open a page or a chat in the new one").takes(&["paneId", "direction", "page", "route"], &["paneId"]),
        step(PanesFocus, "Focus pane", "Put the focus in a pane, and bring its tab to the front").takes(&["paneId"], &["paneId"]).repeats(),
        step(PanesResize, "Resize split", "Set how much of a split its first side takes").takes(&["splitId", "ratio"], &["splitId", "ratio"]).repeats(),
        step(PanesClose, "Close pane", "Close a pane of a split and what it shows. tabs_reopen brings it back").takes(&["paneId"], &["paneId"]),
        step(ToolkitList, "List toolkit panes", "List what is open in the toolkit beside a chat, and which pane is in front").looks(Private).takes(&["threadId"], &[]),
        step(ToolkitOpen, "Open in toolkit", "Open something in the toolkit beside a chat: a file at a line, the changes of one file or of all, a terminal, or another pane. It opens behind what the owner looks at, unless `show` is true").takes(&["threadId", "kind", "path", "line", "show"], &["kind"]),
        step(ToolkitShow, "Show toolkit pane", "Bring a pane of the toolkit to the front").takes(&["threadId", "paneId"], &["paneId"]).repeats(),
        step(ToolkitClose, "Close toolkit pane", "Close a pane of the toolkit. Terminals in it keep running").takes(&["paneId"], &["paneId"]),
        step(ToolkitHide, "Hide toolkit", "Hide the toolkit beside the chat, and keep its panes").repeats(),
        step(WindowsList, "List Misty windows", "List the open windows of Misty").looks(Private),
        step(WindowsOpen, "Open Misty window", "Open a page or a chat in a window of its own. A new window always comes to the front, so this needs `show`").takes(&["page", "route", "show"], &["show"]),
        step(WindowsFocus, "Focus Misty window", "Bring a window of Misty to the front").takes(&["windowId"], &["windowId"]).repeats(),
        step(TerminalsList, "List terminals", "List the terminals open in Misty, with their folder, title and what runs in them").looks(Private).takes(&["threadId"], &[]),
        step(TerminalsCreate, "Open terminal", "Open a terminal beside a chat, in its folder, and run a command in it if one is given").takes(&["threadId", "title", "command", "show"], &[]),
        step(TerminalsShow, "Show terminal", "Bring a terminal to the front").takes(&["terminalId"], &["terminalId"]).repeats(),
        step(TerminalsRead, "Read terminal", "Read the last lines of a terminal as plain text, or what came after an earlier read").looks(Outside).takes(&["terminalId", "limit", "cursor"], &["terminalId"]),
        step(TerminalsSend, "Write in terminal", "Write in a terminal, press Enter, or press a key such as Ctrl+C. Not while it asks for a password or an agent works in it").shows(Private).takes(&["terminalId", "text", "enter", "key"], &["terminalId"]),
        step(TerminalsWait, "Wait for terminal", "Wait until what runs in a terminal ends, goes quiet, or writes some words, and give its last lines").looks(Outside).takes(&["terminalId", "until", "query", "cursor", "timeoutMs"], &["terminalId"]),
        step(TerminalsRename, "Rename terminal", "Give a terminal another title").takes(&["terminalId", "title"], &["terminalId"]).repeats(),
        step(TerminalsSplit, "Open terminal beside one", "Open another terminal in the folder of one, as the next tab of its chat").takes(&["terminalId", "title", "command", "show"], &["terminalId"]),
        step(TerminalsClose, "Close terminal", "Close a terminal. One where something runs closes only with `force`, which ends it").takes(&["terminalId", "force"], &["terminalId"]),
        step(InboxList, "List Inbox", "List the notices of the owner's Inbox, the newest first").looks(Outside).takes(&["unread", "limit"], &[]),
        step(InboxMarkRead, "Mark as read", "Mark notices of the Inbox as read").takes(&["noticeIds"], &["noticeIds"]).repeats(),
        step(InboxOpen, "Show Inbox", "Open the Inbox in front of the owner").repeats(),
        step(SearchOpen, "Show search", "Open Misty's search in front of the owner, with some words in it").takes(&["query"], &[]).repeats(),
    ]
};

fn one_of(values: &[&str]) -> Value {
    json!({ "type": "string", "enum": values })
}

fn said(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn whether(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn number(least: u32, most: u32, about: &str) -> Value {
    json!({ "type": "integer", "minimum": least, "maximum": most, "description": about })
}

pub(super) fn field(step: WindowStep, field: &str) -> Option<Value> {
    use WindowStep as W;
    Some(match (step, field) {
        (W::UpdateThread, "labels") => json!({
            "type": "array",
            "items": one_of(&["Feature", "Bug", "Refactor", "Review", "Planning", "Urgent", "Design"]),
            "description": "All the labels it should have. An empty list takes them off",
        }),
        (W::UpdateThread, "note") => said("What the owner reads about it in the list. Replaces the note it has"),
        (W::UpdateThread, "archived") => whether("False brings an archived thread back"),
        (W::UpdateFolder, "worktrees") => whether("Whether new chats in it get a worktree of their own"),
        (W::UpdateFolder | W::RemoveFolder, "folderId") => said("From build_list_folders"),
        (W::TabsList | W::TabsOpen | W::PanesSplit | W::WindowsOpen, "page") => {
            one_of(crate::tools::valid_desktop_pages())
        }
        (W::TabsOpen | W::PanesSplit | W::WindowsOpen, "route") => said(
            "An address inside Misty, as tabs_list and build_list_threads give it, instead of page. Web addresses open with browser_open",
        ),
        (W::TabsMove, "to") => one_of(&["pane", "split", "position", "window", "apart"]),
        (W::TabsMove, "index") => number(0, 200, "With `position`: the place in its row, 0 for the first"),
        (W::TabsReopen, "index") => number(0, 50, "From `closed` of tabs_list. 0, the last one, if left out"),
        (W::TabsMove | W::PanesSplit, "direction") => json!({
            "type": "string",
            "enum": ["left", "right", "up", "down"],
            "description": "Which side of the pane. Right, if left out",
        }),
        (W::PanesResize, "ratio") => json!({ "type": "number", "minimum": 0.1, "maximum": 0.9 }),
        (W::ToolkitOpen, "kind") => one_of(&[
            "changes", "files", "terminal", "browser", "prs", "ports", "tasks", "simulator", "swarm", "overview",
        ]),
        (W::ToolkitOpen, "path") => said(
            "With `files` or `changes`: a file of the chat's folder. Without one, `changes` shows all changed files",
        ),
        (W::UpdateThread, "threadId") => said("From build_list_threads"),
        (_, "threadId") => said("From build_list_threads. Left out, it is this chat"),
        (_, "terminalId") => said("From terminals_list"),
        (W::ToolkitShow | W::ToolkitClose, "paneId") => said("From toolkit_list"),
        (_, "paneId") => said("From tabs_list"),
        (_, "splitId") => said("From tabs_list"),
        (_, "tabId") => said("From tabs_list"),
        (_, "windowId") => said("From windows_list"),
        (W::WindowsOpen, "show") => whether("Must be true: a new window comes in front of the owner"),
        (_, "show") => whether("Bring it in front of the owner. Left out, it opens behind what they look at"),
        (W::TerminalsCreate | W::TerminalsSplit, "command") => said("Typed into the new terminal and run"),
        (W::TerminalsRename, "title") => said("Left out, it gets its own title back"),
        (W::TerminalsRead, "limit") => number(1, 2000, "How many lines. 120, if left out"),
        (W::TerminalsRead, "cursor") => said("`next` of an earlier read, for only what came after it"),
        (W::TerminalsSend, "enter") => whether("Press Enter after the text"),
        (W::TerminalsSend, "key") => one_of(&[
            "ctrl+c", "ctrl+d", "ctrl+z", "escape", "tab", "up", "down", "left", "right",
        ]),
        (W::TerminalsWait, "until") => json!({
            "type": "string",
            "enum": ["exit", "idle", "text"],
            "description": "`exit`, if left out. `text` waits for the words in query",
        }),
        (W::TerminalsWait, "query") => said("The words to wait for in what is written from now on"),
        (W::TerminalsWait, "cursor") => said(
            "`next` of a terminals_send or terminals_read, so that words written since then count too",
        ),
        (W::TerminalsWait, "timeoutMs") => number(1_000, 120_000, "30000, if left out"),
        (W::TerminalsClose, "force") => whether("Also when something still runs in it"),
        (W::InboxList, "unread") => whether("Only what the owner hasn't read"),
        (W::InboxList, "limit") => number(1, 100, "30, if left out"),
        (W::InboxMarkRead, "noticeIds") => json!({
            "type": "array",
            "items": { "type": "string" },
            "minItems": 1,
            "maxItems": 100,
            "description": "From inbox_list",
        }),
        _ => return None,
    })
}
