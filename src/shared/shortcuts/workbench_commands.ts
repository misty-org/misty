// Adapted from Orca src/shared/keybindings/definitions-core-{1,2,3,4}.ts,
// MIT, Copyright (c) 2026 Lovecast Inc. Keep upstream Orca command IDs searchable. A null
// binding leaves a command available to the launcher and custom assignments.
import { command } from "./factory";
import type { ShortcutCommandDefinition } from "./shortcut_types";

function desktop(
  id: string,
  label: string,
  description: string,
  aliases: string[],
  mac: string | null = null,
  windows: string | null = null,
  category = "Workspaces",
): ShortcutCommandDefinition {
  return {
    ...command("workspace." + id, label, {
      category,
      description,
      scope: "workspace",
      aliases,
      mac,
      windows,
    }),
    desktopOnly: true,
  };
}
export const pageSearchCommands = (["settings", "page"] as const).map((scope) =>
  command(scope + ".search", scope === "settings" ? "Search Settings" : "Search this page", {
    description:
      scope === "settings"
        ? "Find a setting by name or keyword."
        : "Focus the visible page filter.",
    category: "Navigation",
    scope: scope === "settings" ? "tool:settings" : "tool:page",
    mac: "Cmd+F",
    windows: "Ctrl+F",
    allowShadowing: true,
    allowInEditable: true,
    desktopOnly: true,
  }),
);

export const workbenchCommands: ShortcutCommandDefinition[] = [
  ...pageSearchCommands,
  command("tab.newTerminal", "New terminal tab", {
    description: "Open a fresh private shell in Workbench.",
    aliases: ["new shell", "tab.newTerminal"],
    category: "Workspaces",
    scope: "workspace",
    desktopOnly: true,
  }),
  command("tab.closeAll", "Close all editor tabs", {
    description: "Close saved, unpinned files in the focused editor.",
    category: "Editor",
    scope: "workspace",
    desktopOnly: true,
    mac: "Cmd+Option+W",
    windows: "Ctrl+Alt+W",
  }),
  command("editor.toggleChangesView", "Toggle Git changes for this file", {
    description: "Compare the saved workspace file with Git.",
    category: "Editor",
    aliases: ["diff", "editor.toggleChangesView"],
    scope: "workspace",
    desktopOnly: true,
  }),
  // T3 owns Mod+Shift+R in the composer, WebKit owns it in a browser.
  command("app.forceReload", "Reload Misty window", {
    description: "Confirm and reload this window after saving recovery data.",
    category: "View",
    aliases: ["force reload", "restart UI"],
    desktopOnly: true,
    scope: "workspace",
  }),
  desktop("show_checks", "Show checks", "Reveal checks on the focused pull request.", [
    "sidebar.checks.toggle",
    "CI",
    "pull request",
  ]),
  desktop(
    "toggle_sleeping",
    "Toggle sleeping workspaces",
    "Show or hide sleeping workspaces in the sidebar.",
    ["sidebar.sleepingWorkspaces.toggle"],
  ),
  desktop(
    "toggle_children",
    "Toggle child workspaces",
    "Fold or expand the current workspace family.",
    ["sidebar.childWorkspaces.toggle"],
  ),
  desktop(
    "focus_list",
    "Focus workspace list",
    "Reveal and focus the active workspace in Workbench.",
    ["sidebar.focusWorktreeList", "worktree list"],
    "Cmd+Option+0",
    "Ctrl+Alt+0",
  ),
  desktop(
    "toggle_projects",
    "Toggle Projects section",
    "Expand or fold Projects in the Workbench sidebar.",
    ["sidebar.projects.toggleCollapse"],
    "Cmd+Option+Shift+P",
    "Ctrl+Alt+Shift+P",
  ),
  desktop(
    "archive_local",
    "Archive workspace",
    "Hide this workspace after confirmation. Keep its checkout and files.",
    ["workspace.delete", "archive worktree"],
    "Cmd+Shift+Backspace",
    "Ctrl+Shift+Backspace",
  ),
  desktop(
    "worktree_back",
    "Back in workspace history",
    "Return to the previous available workspace in this window.",
    ["worktree.history.back", "previous worktree"],
    "Cmd+Option+ArrowLeft",
    "Ctrl+Alt+ArrowLeft",
  ),
  desktop(
    "worktree_forward",
    "Forward in workspace history",
    "Return to the next available workspace in this window.",
    ["worktree.history.forward", "next worktree"],
    "Cmd+Option+ArrowRight",
    "Ctrl+Alt+ArrowRight",
  ),
  // Keep Misty's numbered tab shortcuts and T3's scoped usage picker.
  ...Array.from({ length: 9 }, (_, index) => {
    const digit = index + 1;
    return desktop(
      "local_" + digit,
      "Select workspace " + digit,
      "Open workspace " + digit + " in Workbench sidebar order.",
      ["workspace.selectByIndex", "worktree " + digit],
      "Cmd+Option+" + digit,
      "Ctrl+Alt+" + digit,
    );
  }),
  desktop(
    "show_commands",
    "Search commands",
    "Open the launcher with the Commands filter.",
    ["worktree.palette", "command palette", "quick commands", "launcher"],
    "Cmd+Shift+P",
    "Ctrl+Shift+P",
    "Navigation",
  ),
  desktop(
    "review_notes",
    "Review private notes",
    "Choose which pull request notes to include in a private agent draft.",
    [
      "sourceControl.sendReviewNotes",
      "send review notes to agent",
      "diff",
      "pull request",
      "private draft",
    ],
  ),
  desktop(
    "toggle_sidebar",
    "Toggle sidebar",
    "Show or hide the workspace sidebar.",
    ["sidebar.left.toggle", "workspace list", "navigation"],
    "Cmd+B",
    "Ctrl+B",
    "View",
  ),
  desktop(
    "show_explorer",
    "Show Explorer",
    "Browse the linked workspace files.",
    ["sidebar.explorer.toggle", "files", "folder", "tree"],
    "Cmd+Shift+E",
    "Ctrl+Shift+E",
  ),
  // Orca's Mod+Shift+M/O are already used for call controls.
  desktop("new_markdown", "New Markdown", "Create a Markdown file in this workspace.", [
    "tab.newMarkdown",
    "new file",
    "notes",
  ]),
  desktop("open_markdown", "Open Markdown", "Search Markdown files in this workspace.", [
    "tab.openMarkdown",
    "open file",
    "notes",
  ]),
  // Mod+Shift+F belongs to T3 chat files.
  desktop("search_files", "Search workspace files", "Find text in the linked workspace.", [
    "sidebar.search.toggle",
    "search in files",
    "find in files",
    "grep",
  ]),
  desktop(
    "show_changes",
    "Show Source Control",
    "Review changes in the linked Git checkout.",
    ["sidebar.sourceControl.toggle", "changes", "Git", "diff", "review"],
    "Cmd+Shift+G",
    "Ctrl+Shift+G",
  ),
  desktop(
    "toggle_dotfiles",
    "Toggle dotfiles",
    "Show or hide dotfiles in Explorer.",
    ["fileExplorer.toggleDotfiles", "hidden files", "explorer"],
    "Cmd+Shift+Period",
    "Ctrl+Shift+Period",
  ),
  desktop(
    "copy_path",
    "Copy file path",
    "Copy the open file’s full path.",
    ["fileExplorer.copyPath", "absolute", "explorer"],
    "Cmd+Option+C",
    "Alt+Shift+C",
  ),
  desktop(
    "copy_relative_path",
    "Copy relative file path",
    "Copy the open file’s path relative to this workspace.",
    ["fileExplorer.copyRelativePath", "relative", "explorer"],
    "Cmd+Option+Shift+C",
    "Ctrl+Alt+Shift+C",
  ),
  desktop(
    "choose_local_agent",
    "Choose a workspace agent",
    "Review the local CLI and checkout before starting.",
    ["tab.newAgent", "new agent", "local"],
    "Cmd+Option+T",
  ),
  desktop(
    "show_simulator",
    "Open simulator",
    "Open the current workspace’s mobile device panel.",
    ["tab.newSimulator", "emulator", "Android", "iOS", "device"],
    "Cmd+Option+Shift+E",
  ),
  // Keep T3 refresh on Mod+R and its all-tab Ctrl+Page* alternates
  // on Windows/Linux. Herdr and the local PTY retain their input.
  desktop(
    "rename_tab",
    "Rename active tab",
    "Set or clear the current tab’s local title.",
    ["tab.rename", "title", "label"],
    "Cmd+Option+Shift+R",
    "Ctrl+Shift+F2",
    "Tabs",
  ),
  desktop(
    "next_terminal_tab",
    "Next terminal tab",
    "Cycle terminals and agent sessions in visible order.",
    ["tab.nextTerminal", "terminal", "next agent session"],
    "Ctrl+PageDown",
    "Ctrl+Shift+PageDown",
    "Tabs",
  ),
  desktop(
    "previous_terminal_tab",
    "Previous terminal tab",
    "Cycle backwards through terminals and agent sessions.",
    ["tab.previousTerminal", "terminal", "previous agent session"],
    "Ctrl+PageUp",
    "Ctrl+Shift+PageUp",
    "Tabs",
  ),
  desktop(
    "next_same_type",
    "Next tab of the same type",
    "Go to the next matching tab in this window.",
    ["tab.nextSameType", "cycle", "switch"],
    "Cmd+Option+RightBracket",
    "Ctrl+Alt+RightBracket",
    "Tabs",
  ),
  desktop(
    "previous_same_type",
    "Previous tab of the same type",
    "Go to the previous matching tab in this window.",
    ["tab.previousSameType", "cycle", "switch"],
    "Cmd+Option+LeftBracket",
    "Ctrl+Alt+LeftBracket",
    "Tabs",
  ),
  desktop(
    "recent_tab",
    "Previous recent tab",
    "Return to the most recently focused other tab.",
    ["tab.previousRecent", "last used", "recent"],
    null,
    null,
    "Tabs",
  ),
  desktop(
    "move_tab_left",
    "Move active tab left",
    "Move this tab left within its group.",
    ["tab.moveLeft", "reorder", "swap"],
    null,
    null,
    "Tabs",
  ),
  desktop(
    "move_tab_right",
    "Move active tab right",
    "Move this tab right within its group.",
    ["tab.moveRight", "reorder", "swap"],
    null,
    null,
    "Tabs",
  ),
];
