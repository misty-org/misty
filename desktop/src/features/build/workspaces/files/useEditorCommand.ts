import { useEffect, useCallback, type RefObject } from "react";
import { shortcutBindingMatches, useShortcutHandler } from "@features/settings/shortcuts";
import { useFileTarget } from "./workspaceFileTarget";
import type { EditorOwner } from "./workspaceDrafts";

export function useEditorCommand(
  command: string,
  owner: EditorOwner,
  anchor: RefObject<HTMLElement | null>,
  run: () => void,
  enabled: boolean,
  overlay = false,
) {
  const source = useFileTarget((state) => state.source);
  const eligible =
    !!source &&
    source.scope === owner.scope &&
    source.account === owner.account &&
    source.root === owner.root &&
    source.id === owner.workspaceId &&
    source.viewId === owner.viewId &&
    enabled;
  const current = useCallback(
    () => eligible && useFileTarget.getState().source === source,
    [eligible, source],
  );
  useShortcutHandler(
    command,
    () => {
      if (!current()) return false;
      run();
    },
    current,
  );
  // The private source editor keeps every chord. Bind inside this
  // workspace only, before CodeMirror can act on an assigned shortcut.
  const key = (event: KeyboardEvent) => {
    if (
      !current() ||
      event.defaultPrevented ||
      event.isComposing ||
      event.keyCode === 229 ||
      event.getModifierState("AltGraph") ||
      document.documentElement.dataset.shortcutCapture === "true" ||
      !(event.metaKey || event.ctrlKey || event.altKey || /^F\d+$/.test(event.key)) ||
      !shortcutBindingMatches(command, event)
    )
      return;
    event.stopPropagation();
    event.preventDefault();
    if (!event.repeat) run();
  };
  useEffect(() => {
    const pane = anchor.current?.closest("[data-workspace-pane]");
    if (!pane || overlay || !eligible) return;
    const handle = (event: Event) => {
      if (
        event instanceof KeyboardEvent &&
        event.target instanceof Element &&
        event.target.closest(".cm-editor") &&
        !event.target.closest(
          "[data-private-editor],[role=dialog],[role=menu],[inert],[hidden],[data-tab-kept]",
        )
      )
        key(event);
    };
    pane.addEventListener("keydown", handle, true);
    return () => pane.removeEventListener("keydown", handle, true);
  });
  return { current, eligible, key };
}
