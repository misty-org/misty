// T3 Code packages/shared/src/keybindings.ts (3230a8a3).
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import { command } from "./factory";

// Preserve New Tab, Close Tab, and the Workbench board on both platforms.
const panelActions = [
  ["toggle", "Toggle agent side panel", "Shift+B", "Show or hide the focused agent’s toolkit."],
  [
    "toggleMaximized",
    "Widen or restore agent side panel",
    "E",
    "Expand a side pane, including a parked pane, or restore its width.",
  ],
  ["new", "Open pane menu", "Shift+T", "Choose another tool in the open side panel."],
  [
    "close",
    "Close active side pane",
    "Shift+W",
    "Close the active side pane. Terminals and pinned browser pages stay open.",
  ],
] as const;
export const panelCommands = panelActions.map(([id, label, key, description]) =>
  command("rightPanel." + id, label, {
    category: "Agent side panel",
    description,
    scope: "workspace",
    desktopOnly: true,
    allowInEditable: true,
    mac: "Cmd+Option+" + key,
    windows: "Ctrl+Alt+" + key,
  }),
);
