// Orca src/shared/keybindings/definitions-core-{3,4}.ts, 298e05870a.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { command } from "./factory";

// These chords belong to the focused local Shells pane only. On Linux and
// Windows, leave readline Ctrl+F, Ctrl+W, Ctrl+[ and Ctrl+] available. Use
// the existing Shells prefix or assign a different shortcut in Settings.
const actions = [
  [
    "switchInputSource",
    "Switch input source",
    "Let the operating system handle its input language shortcut without sending it to the shell.",
  ],
  [
    "toggleNativeChat",
    "Switch between chat and terminal",
    "Show the verified local agent chat or return to its running shell.",
    "Cmd+Shift+J",
    "Ctrl+Shift+F11",
    "Ctrl+Shift+J",
  ],
  [
    "copySessionId",
    "Copy session ID",
    "Copy the provider ID for the local agent session in this pane.",
  ],
  ["clearPaneTitle", "Clear pane title", "Return to the title reported by the shell."],
  ["setTitle", "Rename pane", "Set the name of the current Shells pane."],
  ["clear", "Clear terminal", "Clear the visible terminal buffer without running a command."],
  ["equalizePaneSizes", "Equalize pane sizes", "Balance the splits in the current terminal tab."],
  [
    "copySelection",
    "Copy terminal selection",
    "Copy selected text. Ctrl+C still interrupts when there is no selection.",
    "Cmd+C",
    "Ctrl+Shift+C",
    "Ctrl+C",
  ],
  [
    "selectAll",
    "Select all terminal text",
    "Select the entire buffer in the active shell.",
    "Cmd+A",
    "Ctrl+Shift+A",
  ],
  [
    "paste",
    "Paste into terminal",
    "Paste clipboard text into the focused shell.",
    "Cmd+V",
    "Ctrl+Shift+V",
    "Shift+Insert",
  ],
  ["search", "Find in terminal", "Search the active terminal buffer.", "Cmd+F", "Ctrl+Shift+F"],
  [
    "focusNextPane",
    "Focus next terminal pane",
    "Move to the next split in this terminal tab.",
    "Cmd+RightBracket",
  ],
  [
    "focusPreviousPane",
    "Focus previous terminal pane",
    "Move to the previous split in this terminal tab.",
    "Cmd+LeftBracket",
  ],
  [
    "expandPane",
    "Zoom or restore terminal pane",
    "Show the current pane alone or restore the split.",
    "Cmd+Shift+Enter",
    "Ctrl+Shift+Enter",
  ],
  ["closePane", "Close terminal pane", "Ask before stopping the active shell.", "Cmd+W"],
  [
    "splitRight",
    "Split terminal right",
    "Open another shell beside this one.",
    "Cmd+D",
    "Ctrl+Shift+D",
  ],
  [
    "splitDown",
    "Split terminal down",
    "Open another shell below this one.",
    "Cmd+Shift+D",
    "Alt+Shift+D",
  ],
] as const;

export const terminalCommands = actions.map(
  ([id, label, description, mac = null, windows = null, windowsAlternate = null]) =>
    command("terminal." + id, label, {
      description,
      category: "Terminal",
      scope: "tool:terminal",
      aliases: ["shells", "terminal", "pane"],
      mac,
      windows,
      windowsAlternate,
      allowInEditable: true,
      desktopOnly: true,
      allowShadowing: true,
    }),
);

// Orca definitions-core-2.ts leaves this manually assignable.
terminalCommands.push(
  command("tab.openQuickCommandsMenu", "Open Quick Commands", {
    description: "Review a saved command for a new private Shells tab on this computer.",
    category: "Terminal",
    scope: "tool:terminal",
    aliases: ["shells", "quick command", "saved commands"],
    mac: null,
    windows: null,
    allowInEditable: true,
    desktopOnly: true,
  }),
);
