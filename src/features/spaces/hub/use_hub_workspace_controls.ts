import { useCallback, useEffect, useMemo, useState } from "react";
import type { KeptTerminal } from "@/features/agents";
import {
  ADDABLE_PANES,
  PANE_SHORTCUT_KEYS,
  defaultWorkspaceState,
  type HubWorkspaceState,
  type TileId,
} from "./hub_workspaces";
import {
  useHubWorkspaces,
  updateHubWorkspaces,
  createHubWorkspace,
  selectHubWorkspace,
} from "./workspace_navigation";

type HubView = "dashboard" | TileId;
function shortcutOwned(event: KeyboardEvent) {
  return (
    event.defaultPrevented ||
    event.isComposing ||
    event.repeat ||
    (event.target instanceof Element &&
      Boolean(
        event.target.closest(
          'input, textarea, select, [contenteditable], .xterm, [role="dialog"], [role="menu"]',
        ),
      ))
  );
}
export function useHubWorkspaceControls(spaceId: string) {
  const [view, setView] = useState<HubView>("dashboard");
  const wsState = useHubWorkspaces(spaceId);
  const [focusedKey, setFocusedKey] = useState("");
  const activeWorkspace = useMemo(
    () => wsState.workspaces.find((ws) => ws.id === wsState.activeId) ?? wsState.workspaces[0]!,
    [wsState],
  );

  const commitWorkspaces = useCallback(
    (updater: (prev: HubWorkspaceState) => HubWorkspaceState) => {
      updateHubWorkspaces(spaceId, updater);
    },
    [spaceId],
  );

  useEffect(() => {
    setView("dashboard");
  }, [spaceId, wsState.activeId]);

  useEffect(() => {
    if (view === "dashboard") return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        if (shortcutOwned(event)) return;
        setView("dashboard");
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [view]);

  const swapPanes = useCallback(
    (fromKey: string, toKey: string) => {
      if (fromKey === toKey) return;
      commitWorkspaces((prev) => ({
        ...prev,
        workspaces: prev.workspaces.map((ws) => {
          if (ws.id !== prev.activeId) return ws;
          const a = ws.panes.findIndex((p) => p.key === fromKey);
          const b = ws.panes.findIndex((p) => p.key === toKey);
          if (a < 0 || b < 0) return ws;
          const panes = [...ws.panes];
          const tmp = panes[a]!;
          panes[a] = panes[b]!;
          panes[b] = tmp;
          return { ...ws, panes };
        }),
      }));
    },
    [commitWorkspaces],
  );

  const addPane = useCallback(
    (kind: TileId, extra?: { terminalId?: string; folder?: string }) => {
      const key = `p-${kind}-${crypto.randomUUID().slice(0, 8)}`;
      commitWorkspaces((prev) => ({
        ...prev,
        workspaces: prev.workspaces.map((ws) =>
          ws.id === prev.activeId ? { ...ws, panes: [...ws.panes, { key, kind, ...extra }] } : ws,
        ),
      }));
      setFocusedKey(key);
      setView("dashboard");
    },
    [commitWorkspaces],
  );

  const removePane = useCallback(
    (key: string) => {
      commitWorkspaces((prev) => ({
        ...prev,
        workspaces: prev.workspaces.map((ws) => {
          if (ws.id !== prev.activeId || ws.panes.length <= 1) return ws;
          return { ...ws, panes: ws.panes.filter((p) => p.key !== key) };
        }),
      }));
    },
    [commitWorkspaces],
  );

  const selectWorkspace = useCallback(
    (id: string) => {
      selectHubWorkspace(spaceId, id);
      setView("dashboard");
    },
    [spaceId],
  );

  const createWorkspace = useCallback(() => {
    createHubWorkspace(spaceId);
    setView("dashboard");
  }, [spaceId]);

  const renameWorkspace = useCallback(
    (id: string, nextName: string) => {
      const cleaned = nextName.trim();
      if (!cleaned) return;
      commitWorkspaces((prev) => ({
        ...prev,
        workspaces: prev.workspaces.map((ws) => (ws.id === id ? { ...ws, name: cleaned } : ws)),
      }));
    },
    [commitWorkspaces],
  );

  const deleteWorkspace = useCallback(
    (id: string) => {
      commitWorkspaces((prev) => {
        if (prev.workspaces.length <= 1) return prev;
        const remaining = prev.workspaces.filter((ws) => ws.id !== id);
        return {
          activeId: prev.activeId === id ? remaining[0]!.id : prev.activeId,
          workspaces: remaining,
        };
      });
      setView("dashboard");
    },
    [commitWorkspaces],
  );

  const resetWorkspace = useCallback(() => {
    const fresh = defaultWorkspaceState().workspaces[0]!;
    commitWorkspaces((prev) => ({
      ...prev,
      workspaces: prev.workspaces.map((ws) =>
        ws.id === prev.activeId ? { ...ws, panes: fresh.panes } : ws,
      ),
    }));
  }, [commitWorkspaces]);

  useEffect(() => {
    if (view !== "dashboard") return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (!event.altKey || event.metaKey || event.ctrlKey || event.shiftKey) return;
      if (shortcutOwned(event)) return;
      const digit = event.code.startsWith("Digit") ? event.code.slice(5) : event.key;
      const match = ADDABLE_PANES.find((kind) => PANE_SHORTCUT_KEYS[kind] === digit);
      if (!match) return;
      event.preventDefault();
      addPane(match);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [view, addPane]);

  const attachTerminal = useCallback(
    (term: KeptTerminal) => {
      const existing = activeWorkspace.panes.find(
        (p) => p.kind === "terminal" && p.terminalId === term.id,
      );
      if (existing) {
        setFocusedKey(existing.key);
        setView("dashboard");
        return;
      }
      addPane("terminal", { terminalId: term.id, folder: term.folder });
    },
    [activeWorkspace.panes, addPane],
  );

  return {
    view,
    setView,
    wsState,
    activeWorkspace,
    focusedKey,
    setFocusedKey,
    addPane,
    removePane,
    selectWorkspace,
    createWorkspace,
    renameWorkspace,
    deleteWorkspace,
    resetWorkspace,
    attachTerminal,
    swapPanes,
  };
}
