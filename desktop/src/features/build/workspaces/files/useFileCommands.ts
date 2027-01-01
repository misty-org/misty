import { useCallback, useLayoutEffect, useRef } from "react";
import { useWhileWorkspaceViewFocused, useWorkspaceViewFocusWatch } from "@app/windows";
import type { WorkspaceFileTreeCommands } from "@misty-ui/desktop";
import { useShortcutHandler } from "@features/settings/shortcuts";
import { useFileTarget, type useWorkspaceFileTarget } from "./workspaceFileTarget";

type Explorer = ReturnType<typeof useWorkspaceFileTarget>;
type Command = "focus" | "search" | "newMarkdown" | "openMarkdown";
export function useFileCommands(
  explorer: Explorer,
  git: boolean,
  blocked: boolean,
  simulator: () => void,
  /** Brings the tree on screen where opening a file wouldn't. */
  showTree?: () => void,
) {
  const { source, owner, pending } = explorer;
  const focus = useWorkspaceViewFocusWatch();
  const tree = useRef<WorkspaceFileTreeCommands | null>(null);
  const queued = useRef<{ owner: Explorer["owner"]; command: Command } | undefined>(undefined);
  const active = () => !blocked && focus.now();
  const current = () => active() && !!source && useFileTarget.getState().source === source;

  // Opening files can wait for tab recovery. Never replay an intent on
  // a replacement root, a background pane, or a different Space.
  useLayoutEffect(() => {
    const request = queued.current;
    if (!request) return;
    if (!active() || owner !== request.owner || !explorer.request) {
      queued.current = undefined;
      return;
    }
    if (tree.current && current()) {
      queued.current = undefined;
      tree.current[request.command]?.();
    }
  });
  const dropQueuedOnLeave = useCallback(() => () => void (queued.current = undefined), []);
  useWhileWorkspaceViewFocused(dropQueuedOnLeave);
  function reveal(command: Command) {
    if (!current()) return false;
    if (tree.current) {
      if (!tree.current[command]) return false;
      tree.current[command]();
    } else {
      queued.current = { owner, command };
      showTree?.();
      source!.open();
    }
  }
  function copy(absolute: boolean) {
    if (!current() || !tree.current?.copy) return false;
    tree.current.copy(absolute);
  }
  const canCopy = () => current() && !!tree.current?.copy;
  useShortcutHandler("workspace.show_explorer", () => reveal("focus"), current);
  useShortcutHandler("workspace.new_markdown", () => reveal("newMarkdown"), current);
  useShortcutHandler("workspace.open_markdown", () => reveal("openMarkdown"), current);
  useShortcutHandler("workspace.search_files", () => reveal("search"), current);
  useShortcutHandler("workspace.copy_path", () => copy(true), canCopy);
  useShortcutHandler("workspace.copy_relative_path", () => copy(false), canCopy);
  useShortcutHandler(
    "workspace.toggle_dotfiles",
    () => tree.current?.toggleDotfiles(),
    () => current() && !!tree.current,
  );
  useShortcutHandler(
    "workspace.show_changes",
    () => source?.run?.("review"),
    () => current() && git,
  );
  useShortcutHandler(
    "workspace.choose_local_agent",
    () => source?.run?.("agent"),
    () => current() && !pending,
  );
  useShortcutHandler("workspace.show_simulator", simulator, active);
  return tree;
}
