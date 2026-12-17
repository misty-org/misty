// T3 Code packages/shared/src/keybindings.ts at 3230a8a3.
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import { command } from "./factory";

const actions = [
  [
    "chat.new",
    "New thread in this channel",
    "N",
    "Review a new thread in the focused agent channel.",
    "Chat",
  ],
  [
    "themeEditor.toggle",
    "Edit workspace colors",
    "U",
    "Customize the canvas and accent for Light and Dark on this desktop.",
    "Appearance",
  ],
  [
    "theme.select",
    "Choose appearance",
    "Y",
    "Choose System, Light or Dark for this device.",
    "Appearance",
  ],
  [
    "appearance.cycle",
    "Cycle appearance",
    "L",
    "Switch between System, Light and Dark in order.",
    "Appearance",
  ],
  [
    "chat.citeSelection",
    "Cite selected response",
    "J",
    "Add the selected assistant excerpt to this thread’s draft.",
    "Chat",
  ],
  [
    "pullRequest.copyNumber",
    "Copy pull request number",
    "K",
    "Copy the number of the focused pull request, including the #.",
    "Workspaces",
  ],
  [
    "thread.undo",
    "Undo latest thread archive",
    "Z",
    "Restore the most recently archived thread while its Undo notice is available.",
    "Agent threads",
  ],
] as const;
export const contextCommands = actions.map(([id, label, key, description, category]) => {
  // Preserve the floating terminal, companion and native edit Undo bindings.
  const chord = id === "thread.undo" ? key : "Shift+" + key;
  return command(id, label, {
    category,
    description,
    scope: "workspace",
    desktopOnly: true,
    allowInEditable: id === "chat.citeSelection" || id === "chat.new",
    mac: "Cmd+Option+" + chord,
    windows: "Ctrl+Alt+" + chord,
  });
});
