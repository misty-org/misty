import { command } from "./factory";

const actions = [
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
    "pullRequest.copyNumber",
    "Copy pull request number",
    "K",
    "Copy the number of the focused pull request, including the #.",
    "Workspaces",
  ],
] as const;
export const contextCommands = actions.map(([id, label, key, description, category]) => {
  return command(id, label, {
    category,
    description,
    scope: "workspace",
    desktopOnly: true,
    mac: "Cmd+Option+Shift+" + key,
    windows: "Ctrl+Alt+Shift+" + key,
  });
});
