import { command } from "./factory";

type Keys = string | null | [string, string];

const pair = (keys: Keys): [string | null, string | null] =>
  Array.isArray(keys) ? keys : [keys, null];

/** Answered by Files itself, for the items the keyboard is on. */
function files(
  id: string,
  label: string,
  description: string,
  mac: Keys,
  windows: Keys,
  aliases: string[] = [],
) {
  const [macKey, macAlternate] = pair(mac);
  const [windowsKey, windowsAlternate] = pair(windows);
  return command(`files.${id}`, label, {
    description,
    category: "Files",
    scope: "tool:files",
    aliases,
    mac: macKey,
    macAlternate,
    windows: windowsKey,
    windowsAlternate,
    desktopOnly: true,
    allowShadowing: true,
  });
}

const tagCommands = Array.from({ length: 7 }, (_, index) =>
  files(
    `tag_${index + 1}`,
    `Tag ${index + 1} on or off`,
    `Give the selected items tag ${index + 1} in your list, or take it off.`,
    `Ctrl+${index + 1}`,
    `Ctrl+${index + 1}`,
    ["color", "label"],
  ),
);

export const filesCommands = [
  files(
    "open",
    "Open selected items",
    "Open what is selected in Files.",
    ["Cmd+O", "Cmd+Down"],
    ["Ctrl+O", "Ctrl+Down"],
  ),
  files(
    "up",
    "Enclosing folder",
    "Go to the folder this one is in.",
    "Cmd+Up",
    ["Alt+Up", "Ctrl+Up"],
    ["parent folder", "go up"],
  ),
  files(
    "back",
    "Previous folder",
    "Go back to the folder you were in.",
    "Cmd+LeftBracket",
    ["Alt+Left", "Ctrl+LeftBracket"],
    ["go back"],
  ),
  files(
    "forward",
    "Next folder",
    "Go forward again after going back.",
    "Cmd+RightBracket",
    ["Alt+Right", "Ctrl+RightBracket"],
    ["go forward"],
  ),
  files(
    "go_to_folder",
    "Go to folder",
    "Type the path of a folder to open it.",
    "Cmd+Shift+G",
    "Ctrl+Shift+G",
    ["path"],
  ),
  files("go_home", "Go to Home", "Open your home folder.", "Cmd+Shift+H", "Ctrl+Shift+H"),
  files("go_desktop", "Go to Desktop", "Open the Desktop folder.", "Cmd+Shift+D", "Ctrl+Shift+D"),
  files(
    "go_documents",
    "Go to Documents",
    "Open the Documents folder.",
    "Cmd+Shift+O",
    "Ctrl+Shift+O",
  ),
  files("go_downloads", "Go to Downloads", "Open the Downloads folder.", "Cmd+Alt+L", "Ctrl+Alt+L"),
  files(
    "go_applications",
    "Go to Applications",
    "Open the Applications folder.",
    "Cmd+Shift+A",
    "Ctrl+Shift+A",
    ["apps"],
  ),
  files(
    "quick_look",
    "Quick Look",
    "Look at the selected file without opening it. Space does this too.",
    "Cmd+Y",
    null,
    ["preview"],
  ),
  files(
    "info",
    "Show or hide info",
    "Show or hide the details beside your files.",
    "Cmd+I",
    ["Alt+Enter", "Ctrl+I"],
    ["get info", "inspector", "details"],
  ),
  files("search", "Search this folder", "Move to the search field in Files.", "Cmd+F", "Ctrl+F", [
    "find",
  ]),
  files("select_all", "Select all items", "Select everything the folder shows.", "Cmd+A", "Ctrl+A"),
  files(
    "copy",
    "Copy selected items",
    "Copy items, to paste them in another folder.",
    "Cmd+C",
    "Ctrl+C",
  ),
  files(
    "cut",
    "Cut selected items",
    "Cut items, to move them to another folder.",
    "Cmd+X",
    "Ctrl+X",
    ["move"],
  ),
  files(
    "paste",
    "Paste items here",
    "Put the copied or cut items in this folder.",
    "Cmd+V",
    "Ctrl+V",
  ),
  files("copy_path", "Copy path", "Copy where the selected items are.", "Cmd+Alt+C", "Ctrl+Alt+C"),
  files(
    "duplicate",
    "Duplicate selected items",
    "Make a copy of each item beside it.",
    "Cmd+D",
    "Ctrl+D",
  ),
  files("rename", "Rename selected item", "Give the selected item another name.", "F2", "F2"),
  files("new_folder", "New folder", "Make a folder in this one.", "Cmd+Shift+N", "Ctrl+Shift+N", [
    "create folder",
  ]),
  files(
    "trash",
    "Move to Trash",
    "Move the selected items to the Trash.",
    "Cmd+Backspace",
    ["Delete", "Ctrl+Backspace"],
    ["delete", "remove"],
  ),
  files(
    "delete_now",
    "Delete immediately",
    "Delete the selected items for good, after asking.",
    "Cmd+Alt+Backspace",
    ["Shift+Delete", "Ctrl+Alt+Backspace"],
    ["remove forever"],
  ),
  files("undo", "Undo file change", "Take back the last change to your files.", "Cmd+Z", "Ctrl+Z"),
  files("redo", "Redo file change", "Make the change again.", "Cmd+Shift+Z", [
    "Ctrl+Y",
    "Ctrl+Shift+Z",
  ]),
  files(
    "reveal",
    "Show in the system's file manager",
    "Show the selected item outside Misty.",
    "Cmd+R",
    "Ctrl+R",
    ["finder", "explorer", "reveal"],
  ),
  files(
    "toggle_hidden",
    "Show or hide hidden files",
    "Show or hide items whose name starts with a dot.",
    "Cmd+Shift+Period",
    "Ctrl+Shift+Period",
    ["dotfiles"],
  ),
  files("view_grid", "View as grid", "Show items as pictures.", "Cmd+Alt+1", "Ctrl+Alt+1", [
    "icons",
  ]),
  files("view_list", "View as list", "Show items in rows.", "Cmd+Alt+2", "Ctrl+Alt+2"),
  files(
    "view_columns",
    "View as columns",
    "Show each folder beside the one before it.",
    "Cmd+Alt+3",
    "Ctrl+Alt+3",
  ),
  files(
    "two_panes",
    "One or two panes",
    "Show two folders side by side, or go back to one.",
    "Cmd+Backslash",
    "Ctrl+Backslash",
    ["split", "side by side"],
  ),
  files(
    "copy_to_other",
    "Copy to the other pane",
    "Copy the selected items to the folder beside this one.",
    "Cmd+Shift+C",
    "Ctrl+Shift+C",
  ),
  files(
    "move_to_other",
    "Move to the other pane",
    "Move the selected items to the folder beside this one.",
    "Cmd+Shift+X",
    "Ctrl+Shift+X",
  ),
  ...tagCommands,
];
