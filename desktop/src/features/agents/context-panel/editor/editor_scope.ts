import { useLayoutEffect, useRef, type KeyboardEvent as ReactKey } from "react";
import { claimShortcuts } from "@/features/shortcuts";
import { useWorkspaceViewId, useSpaceWindowStore } from "@/features/app-windows";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";
import { useFocusedLine } from "./focused_line";
import type { WorkspaceEditorBinding } from "./workspace_editor_navigation";
import { IS_MAC } from "./editor_pane_setup";

// Only the embedding dialog owns this document's state and saves. Copy fields
// explicitly so future workspace actions cannot opt private buffers back in.
export function editorBinding(input?: WorkspaceEditorBinding): WorkspaceEditorBinding | undefined {
  if (!input?.privateBuffer) return input;
  const { text, saved, onChange, onSave, saving, error, theme } = input;
  return { privateBuffer: true, text, saved, onChange, onSave, saving, error, theme };
}

export function useEditorScope(
  path: string,
  line: number,
  dirty: boolean,
  publish: boolean,
  privateBuffer: boolean,
) {
  const viewId = useWorkspaceViewId();
  const spaceId = useSpaceWindowStore((s) => s.identity.spaceId);
  const account = useAgentAccountId();
  const container = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (privateBuffer && container.current) return claimShortcuts(container.current, () => true);
  }, [privateBuffer]);
  useLayoutEffect(() => {
    if (privateBuffer || !publish) return;
    const current = { path, line, dirty, viewId, spaceId, account };
    useFocusedLine.setState({ current });
    return () => {
      if (useFocusedLine.getState().current === current) useFocusedLine.setState({ current: null });
    };
  }, [publish, privateBuffer, path, line, dirty, viewId, spaceId, account]);
  return container;
}

export function privateEditorKey(event: ReactKey<HTMLDivElement>) {
  if (!event.ctrlKey && !event.metaKey && !event.altKey && !/^F\d+$/.test(event.key)) return;
  // A save the inner editor did not handle can still reach its dialog owner.
  if (
    !event.defaultPrevented &&
    (IS_MAC ? event.metaKey : event.ctrlKey) &&
    !event.altKey &&
    !event.shiftKey &&
    event.key.toLowerCase() === "s"
  )
    return;
  event.stopPropagation();
}

export function privateOrHandled(event: KeyboardEvent) {
  return (
    event.defaultPrevented ||
    (event.target instanceof Element && !!event.target.closest("[data-private-editor]"))
  );
}
