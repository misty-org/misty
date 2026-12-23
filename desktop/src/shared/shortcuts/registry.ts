import { browserAvailable } from "@/shared/platform/os";
import type {
  ShortcutBindingPair,
  ShortcutCommandDefinition,
  ShortcutPlatform,
} from "./shortcut_types";
import { callCommands } from "./call_commands";
import { contextCommands } from "./context_commands";
import { panelCommands } from "./panel_commands";
import { composerCommands } from "./composer_commands";
import { navigationCommands } from "./navigation_commands";
import { pickerCommands } from "./picker_commands";
import { chatCommands } from "./chat_commands";
import { command } from "./factory";
import { filesCommands } from "./files_commands";
import { terminalCommands } from "./terminal_commands";
import { dashboardCommands } from "./dashboard_commands";
import { workbenchCommands } from "./workbench_commands";
import { workspaceCommands } from "./workspace_commands";
export type * from "./shortcut_types";
const shellCommands: ShortcutCommandDefinition[] = [
  command("app.open_settings", "Open settings", {
    description: "Open Misty settings.",
    category: "Misty",
    aliases: ["preferences", "configuration"],
    mac: "Cmd+Comma",
    windows: "Ctrl+Comma",
    allowInEditable: true,
    nativeMenu: true,
  }),
  command("account.sign_in", "Sign in", {
    description: "Sign in to sync, share Spaces and use agents.",
    category: "Misty",
    aliases: ["log in", "account", "create account"],
    allowInEditable: true,
    nativeMenu: true,
  }),
  command("account.sign_out", "Sign out", {
    description: "Sign out of Misty on this device.",
    category: "Misty",
    aliases: ["log out", "account"],
    allowInEditable: true,
    nativeMenu: true,
  }),
  command("app.open_chat", "Open Chat", {
    description: "Open a new chat tab.",
    category: "Misty",
    aliases: ["new chat", "message"],
    mac: "Cmd+Shift+J",
    windows: "Ctrl+Shift+J",
    allowInEditable: true,
  }),
  command("space.open_tasks", "Open Tasks", {
    description: "Open tasks across Personal, Spaces, and agents.",
    category: "Spaces",
    aliases: ["projects", "tasks", "issues", "todo", "tracker", "board"],
    mac: "Cmd+Shift+L",
    windows: "Ctrl+Shift+L",
    allowInEditable: true,
  }),
  command("app.open_files", "Go to Files", {
    description: "Browse the files on this computer.",
    category: "Misty",
    aliases: ["open files", "file manager", "folders", "documents", "finder"],
    mac: "Cmd+Shift+K",
    windows: "Ctrl+Shift+K",
    allowInEditable: true,
  }),
  command("app.open_editor", "Go to Editor", {
    description: "Open the Editor page for writing and reviewing code.",
    category: "Misty",
    aliases: ["open editor", "code", "ide", "source"],
    mac: "Cmd+E",
    windows: "Ctrl+E",
    allowInEditable: true,
  }),
  command("tasks.new", "New task", {
    description: "Make a task in the open project.",
    category: "Spaces",
    scope: "tool:space",
    aliases: ["issue", "todo", "create task"],
    mac: null,
    windows: null,
  }),
  command("tasks.new_project", "New project", {
    description: "Make a project in this Space's Projects.",
    category: "Spaces",
    scope: "tool:space",
    aliases: ["project", "create project", "repository"],
    mac: null,
    windows: null,
  }),
  command("app.previous_mode", "Previous mode", {
    description: "Return to the previous mode in this Space.",
    category: "Misty",
    aliases: ["switch mode", "workbench", "humans", "terminal"],
    mac: "Cmd+Shift+Y",
    windows: "Ctrl+Shift+Y",
  }),
  command("app.switch_space", "All Spaces", {
    description: "Open every Space to switch to another.",
    category: "Misty",
    aliases: ["switch space", "spaces", "change space"],
    mac: "Cmd+J",
    windows: "Ctrl+J",
    allowInEditable: true,
  }),
  command("app.zoom_in", "Scale app up", {
    description: "Make Misty's own interface larger.",
    category: "View",
    mac: "Cmd+Plus",
    macAlternate: "Ctrl+Shift+Plus",
    windows: "Ctrl+Plus",
    windowsAlternate: "Ctrl+Shift+Plus",
    allowInEditable: true,
    repeatable: true,
    nativeMenu: true,
  }),
  command("app.zoom_out", "Scale app down", {
    description: "Make Misty's own interface smaller.",
    category: "View",
    mac: "Cmd+Minus",
    macAlternate: "Cmd+Shift+Minus",
    windows: "Ctrl+Minus",
    windowsAlternate: "Ctrl+Shift+Minus",
    allowInEditable: true,
    repeatable: true,
    nativeMenu: true,
  }),
  command("app.zoom_reset", "Reset app scale", {
    description: "Return Misty's own interface to its default scale.",
    category: "View",
    mac: "Cmd+0",
    macAlternate: "Cmd+Shift+0",
    windows: "Ctrl+0",
    windowsAlternate: "Ctrl+Shift+0",
    allowInEditable: true,
    nativeMenu: true,
  }),
];

const spaceSections = ["Chat", "Tasks"] as const;

const tabAndToolCommands = [
  ...spaceSections.map((label, index) =>
    command(`space.section_${index + 1}`, `Open ${label}`, {
      description: `Open this Space's ${label}.`,
      category: "Spaces",
      scope: "tool:space",
      aliases: ["space", "section", label.toLowerCase()],
      mac: `Cmd+${index + 1}`,
      windows: `Ctrl+${index + 1}`,
      allowInEditable: true,
      allowShadowing: true,
    }),
  ),
  ...Array.from({ length: 9 }, (_, index) =>
    command(
      `workspace.tab_${index + 1}`,
      index === 8 ? "Select last tab" : `Select tab ${index + 1}`,
      {
        description:
          index === 8
            ? "Select the last tab in the focused pane."
            : `Select tab ${index + 1} in the focused pane.`,
        category: "Tabs",
        scope: "workspace",
        mac: `Cmd+${index + 1}`,
        windows: `Ctrl+${index + 1}`,
        allowInEditable: true,
      },
    ),
  ),
];

export const shortcutCommandRegistry: ShortcutCommandDefinition[] = [
  ...shellCommands,
  ...workspaceCommands,
  ...workbenchCommands,
  ...tabAndToolCommands,
  ...chatCommands.filter(({ id }) => id !== "chat.browser" || browserAvailable()),
  ...contextCommands,
  ...panelCommands,
  ...composerCommands,
  ...terminalCommands,
  ...dashboardCommands,
  ...pickerCommands,
  ...navigationCommands,
  ...callCommands,
  ...filesCommands,
];

export const shortcutCommandsById = new Map(
  shortcutCommandRegistry.map((definition) => [definition.id, definition]),
);

export function defaultBindingsFor(
  definition: ShortcutCommandDefinition,
  platform: ShortcutPlatform,
): ShortcutBindingPair {
  return definition.defaults[platform];
}
