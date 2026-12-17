// Adapted from T3 Code packages/shared/src/keybindings.ts (3230a8a3).
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import { command } from "./factory";

export const threadSlots = Array.from({ length: 9 }, (_, i) => i + 1);
function thread(
  id: string,
  label: string,
  key: string,
  description: string,
  allowInEditable = false,
) {
  return command("thread." + id, label, {
    category: "Agent threads",
    scope: "tool:threads",
    desktopOnly: true,
    description,
    allowInEditable,
    allowShadowing: true,
    // macOS binds Command+Shift+brackets to Window > Previous / Next Tab.
    mac: (id === "previous" || id === "next" ? "Ctrl+" : "Cmd+") + key,
    windows: "Ctrl+" + key.replace("Option", "Alt"),
  });
}
const inThread = {
  category: "Agent threads",
  scope: "workspace",
  desktopOnly: true,
  allowInEditable: true,
} as const;
// Orca src/shared/keybindings/definitions-core-4. Only the open item
// owns these commands. Back keeps its workspace meaning outside the item.
const itemScope = {
  category: "Agent items",
  scope: "tool:bot-item",
  desktopOnly: true,
  allowShadowing: true,
  allowInEditable: true,
} as const;
export const navigationCommands = [
  command("botItem.back", "Back to items", {
    ...itemScope,
    mac: "Cmd+LeftBracket",
    windows: "Alt+ArrowLeft",
    description: "Return to the current list of agent items.",
  }),
  command("botItem.previous", "Previous item", {
    ...itemScope,
    mac: "Cmd+Option+ArrowUp",
    windows: "Ctrl+Alt+ArrowUp",
    description: "Review the previous agent item.",
  }),
  command("botItem.next", "Next item", {
    ...itemScope,
    mac: "Cmd+Option+ArrowDown",
    windows: "Ctrl+Alt+ArrowDown",
    description: "Review the next agent item.",
  }),
  command("chat.newWithoutProject", "New draft without a project", {
    ...inThread,
    category: "Chat",
    description: "Open an empty local draft in a new tab in this Space.",
    mac: "Cmd+Option+N",
    windows: "Ctrl+Alt+N",
  }),
  command("chat.newLocal", "New local thread in this project", {
    ...inThread,
    category: "Chat",
    description: "Prepare a new private prompt for this agent on this computer.",
    mac: "Cmd+Option+Shift+D",
    windows: "Ctrl+Alt+Shift+D",
  }),
  command("thread.regenerateTitle", "Suggest a new thread title", {
    ...inThread,
    description: "Review private history and request an editable title from your local CLI.",
  }),
  // Ctrl+Tab and Ctrl+Shift+Tab retain workspace traversal.
  command("thread.recent.next", "Recent threads", {
    ...inThread,
    description: "Hold Control to preview recent threads in this agent channel.",
    mac: "Ctrl+Grave",
  }),
  command("thread.recent.previous", "Recent threads in reverse", {
    ...inThread,
    description: "Step backwards through recent threads in this agent channel.",
    mac: "Ctrl+Shift+Grave",
  }),
  command("thread.toggleRead", "Mark thread read or unread here", {
    ...inThread,
    description: "Change the current thread’s read indicator in this window.",
  }),
  command("thread.popout", "Open or return from a thread window", {
    ...inThread,
    description: "Open this thread in its own window or return to the original.",
  }),
  ...(["Next", "Previous"] as const).map((direction) => {
    const key = direction === "Next" ? "F6" : "Shift+F6";
    return command(
      "workspace.focus" + direction,
      "Focus " + direction.toLowerCase() + " workspace area",
      {
        category: "Navigation",
        scope: "workspace",
        desktopOnly: true,
        allowInEditable: true,
        mac: key,
        macAlternate: "Cmd+" + key,
        windows: key,
        windowsAlternate: "Ctrl+" + key,
        description:
          "Move keyboard focus between the visible sidebar, panes, composer and side panel.",
      },
    );
  }),
  ...threadSlots.map((n) =>
    thread(
      "jump." + n,
      "Open visible thread " + n,
      String(n),
      "Open thread " + n + " in the focused Agent threads list after filtering.",
      true,
    ),
  ),
  thread(
    "previous",
    "Open previous thread",
    "Shift+LeftBracket",
    "Open the thread before the focused row.",
    true,
  ),
  thread(
    "next",
    "Open next thread",
    "Shift+RightBracket",
    "Open the thread after the focused row.",
    true,
  ),
  thread("copyReference", "Copy thread link", "Shift+C", "Copy a link to the focused thread."),
  thread("settle", "Settle or reopen thread", "Shift+S", "Settle the focused thread or reopen it."),
  // Keep Mod+Shift+P for Search commands everywhere.
  thread(
    "pin",
    "Pin or unpin thread",
    "Option+Shift+P",
    "Pin the focused thread or remove its pin.",
  ),
];
