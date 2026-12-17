// Adapted from T3 Code packages/shared/src/keybindings.ts (3230a8a3).
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import { command } from "./factory";

function composer(id: string, label: string, mac: string, description: string, windows?: string) {
  return command(id, label, {
    category: "Agent composer",
    scope: "workspace",
    desktopOnly: true,
    description,
    mac,
    windows: windows ?? mac.replace("Cmd", "Ctrl").replace("Option", "Alt"),
    allowInEditable: true,
  });
}

const review = {
  category: "Agent composer",
  desktopOnly: true,
  allowInEditable: true,
};

export const composerCommands = [
  // Resolved in the editor after IME, Vim, suggestions and list handling.
  // These contexts are mutually exclusive. When ordinary Send needs Mod,
  // the composer adds Shift to the unmodified Mod+Enter action.
  command("composer.cycleHost", "Review next device", {
    ...review,
    scope: "tool:composer-draft",
    description:
      "Choose another ready computer for this private channel before sending a first message.",
  }),
  command("composer.sendBackground", "Start in background", {
    ...review,
    scope: "tool:composer-draft",
    description:
      "Review the first private message and open a fresh thread. Add Shift if Send requires a modifier.",
    mac: "Cmd+Enter",
    windows: "Ctrl+Enter",
    macAlternate: "Cmd+Option+Enter",
    windowsAlternate: "Ctrl+Alt+Enter",
  }),
  command("composer.sendAndNewThread", "Send and start a new thread", {
    ...review,
    scope: "tool:composer-thread",
    description: "Review a private send and create a fresh thread after it is accepted.",
    mac: "Cmd+Option+Enter",
    windows: "Ctrl+Alt+Enter",
  }),
  command("composer.sendAndNextThread", "Send and go to next thread", {
    ...review,
    scope: "tool:composer-thread",
    description:
      "Review a private send and the next thread. Add Shift if Send requires a modifier.",
    mac: "Cmd+Enter",
    windows: "Ctrl+Enter",
  }),
  // Keep the call, Activity, Explorer and dotfile shortcuts available.
  composer(
    "modelPicker.toggle",
    "Toggle model picker",
    "Cmd+Option+Shift+M",
    "Choose a model in the focused agent composer.",
  ),
  composer(
    "composer.effort",
    "Choose reasoning effort",
    "Cmd+Shift+R",
    "Open the current model’s effort menu.",
  ),
  composer(
    "composer.increaseEffort",
    "Increase reasoning effort",
    "Ctrl+Shift+Period",
    "Cycle forward through the current model’s effort levels.",
    "Ctrl+Alt+Shift+Period",
  ),
  composer(
    "composer.decreaseEffort",
    "Decrease reasoning effort",
    "Ctrl+Shift+Comma",
    "Cycle backward through the current model’s effort levels.",
    "Ctrl+Alt+Shift+Comma",
  ),
  composer(
    "composer.mode",
    "Open permission mode menu",
    "Cmd+Option+Shift+I",
    "Review the visible mode options in the focused composer.",
  ),
  composer(
    "composer.workspace",
    "Choose draft workspace",
    "Cmd+Shift+X",
    "Review a private draft in the current chat or an isolated checkout.",
  ),
  composer(
    "composer.branch",
    "Choose starting branch",
    "Cmd+Option+Shift+G",
    "Choose a local or remote-tracking branch for a private worktree.",
  ),
  composer(
    "composer.previousWorktree",
    "Use previous worktree",
    "Cmd+Option+Shift+X",
    "Review the last private worktree from this chat.",
  ),
  composer(
    "composer.host",
    "Open device menu",
    "Cmd+Option+Shift+H",
    "Review the devices listed for this agent.",
  ),
  composer(
    "thread.steerQueuedMessage",
    "Steer with the first queued message",
    "Cmd+Option+Shift+Enter",
    "Review your first queued private prompt for the active local reply.",
  ),
  composer(
    "thread.editQueuedMessage",
    "Edit latest queued message",
    "Option+ArrowUp",
    "Edit your last queued message from the start of the composer.",
  ),
  ...(["previous", "next"] as const).map((direction) => {
    const key = "Shift+Arrow" + (direction === "next" ? "Down" : "Up");
    return command("modelPicker." + direction + "Provider", "Show " + direction + " provider", {
      category: "Model picker",
      scope: "tool:model-picker",
      desktopOnly: true,
      allowShadowing: true,
      allowInEditable: true,
      description: "Filter a multi-provider model picker without selecting a model.",
      mac: "Cmd+" + key,
      windows: "Ctrl+" + key,
    });
  }),
];
