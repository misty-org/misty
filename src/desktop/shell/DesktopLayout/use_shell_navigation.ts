import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  activeLayoutView,
  allLayoutViews,
  dockLeaves,
  spaceWindow,
  useSpaceWindowStore,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type WorkspaceView,
} from "@/features/app-windows";
import {
  getPanelConversation,
  spaceChatPath,
  useSpaceConversationList,
  useWindowSpace,
} from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import { useMistyPanelStore } from "@/features/agents";
import {
  dedicatedMode,
  localPagePath,
  modeChoices,
  modeLabels,
  navigationKey,
  useNavigationOwner,
  type ShellMode,
} from "./shell_modes";

import { createTerminalHandoff } from "./terminal_handoff";

type Open = (tab: WorkspaceView) => void;

export function modeDestination(mode: ShellMode, id: string | null, personal: boolean) {
  if (mode === "terminal") return localPagePath(id, "terminal");
  if (mode === "humans") return !id || personal ? "/home" : spaceChatPath(id);
  return localPagePath(id, "workbench");
}

// Keep each mode's pane alive. Never repurpose an editor, a draft or a terminal as a shortcut.
export function revealDestination(route: string, onOpen: Open, matchSection = false) {
  const store = useWorkspaceStore.getState();
  if (store.side !== spaceWindow().key) return;
  const request = workspaceSurfaceFromRoute(route);
  if (!request) return;
  const existing = allLayoutViews(store.layout)
    .filter((v) => {
      if (v.placeholder) return false;
      if (v.route === route) return true;
      const path = v.route.split(/[?#]/)[0];
      return matchSection && (path === route || path.startsWith(route + "/"));
    })
    .sort((a, b) => b.lastFocusedAt - a.lastFocusedAt)[0];
  onOpen(existing ?? store.addSurface(request));
}

export function useShellNavigation(onOpen: Open) {
  const { account, profile, windowId } = useNavigationOwner();
  const space = useWindowSpace();
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const personal = !id || Boolean(space?.is_personal);
  const keyFor = (sid: string | null) => navigationKey(account, profile, windowId, sid);
  const key = keyFor(id);
  const currentKey = useRef<string | null>(key);
  const terminalHandoff = useMemo(() => createTerminalHandoff(key), [key]);
  useLayoutEffect(() => {
    currentKey.current = key;
    return () => {
      currentKey.current = null;
    };
  }, [key]);
  const choice = modeChoices.useEntry(key);
  const route = useWorkspaceStore((s) => activeLayoutView(s.layout)?.route ?? "");
  const conversations = useSpaceConversationList(personal ? "" : (id ?? "")).data;
  const forced = dedicatedMode(route);
  // Focusing an existing technical tab also sets the context for shared pages
  // opened from it. A deep link must not rewrite the saved preference.
  const [tabMode, setTabMode] = useState<{ key: string; mode: ShellMode } | null>(null);
  useLayoutEffect(() => {
    if (forced) setTabMode({ key, mode: forced });
    else setTabMode((current) => (current?.key === key ? current : null));
  }, [key, forced]);
  const mode: ShellMode =
    forced ?? (tabMode?.key === key ? tabMode.mode : undefined) ?? choice?.mode ?? "humans";
  const fallback = modeDestination(choice?.mode ?? "humans", id, personal);
  const modeForSpace = (sid: string) =>
    modeLabels[sid === id ? mode : (modeChoices.get(keyFor(sid))?.mode ?? "humans")];
  const switchMode = useCallback(
    (next: ShellMode) => {
      const state = useWorkspaceStore.getState();
      const identity = spaceWindow();
      if (
        currentKey.current !== key ||
        next === mode ||
        id !== identity.spaceId ||
        state.side !== identity.key ||
        (id && space?.id !== id)
      )
        return;
      const active = activeLayoutView(state.layout);
      const destination = modeDestination(next, id, personal);
      terminalHandoff.switchMode(mode, next, () => {
        // If the previous Terminal is still shown in another split there is
        // already a live viewer. Never mount a second input surface over it.
        const latest = useWorkspaceStore.getState();
        return (
          currentKey.current === key &&
          latest.side === identity.key &&
          Boolean(active) &&
          !dockLeaves(latest.layout.root).some((pane) => pane.activeViewId === active?.id)
        );
      });
      setTabMode(null);
      modeChoices.set(key, (saved) => ({
        mode: next,
        previous: mode,
        views: { ...saved?.views, ...(active && !active.placeholder ? { [mode]: active.id } : {}) },
      }));
      const readable = (channel: string) =>
        conversations?.some(
          (c) => c.id === channel && c.readable !== false && !c.archived_at,
        );
      if (next === "humans" && id && !personal && useMistyPanelStore.getState().chatOpen) {
        const channel = getPanelConversation(id);
        useMistyPanelStore.getState().close();
        revealDestination(
          channel && readable(channel)
            ? spaceChatPath(id, new URLSearchParams({ conversation: channel }))
            : destination,
          onOpen,
        );
        return;
      }
      // Only restore live views in the visible Space. A closed tab is never resurrected.
      const saved = choice?.views[next];
      const view =
        saved && allLayoutViews(state.layout).find((v) => v.id === saved && !v.placeholder);
      if (
        view &&
        (dedicatedMode(view.route) ?? next) === next &&
        (next !== "terminal" || view.route === destination)
      ) {
        const [path, query] = view.route.split("?");
        const inScope =
          (personal && (path === "/home" || path.startsWith("/home/"))) ||
          (id && path.startsWith(`/spaces/${encodeURIComponent(id)}/`));
        const channel = path.includes("/voice/")
          ? path.split("/").pop()
          : new URLSearchParams(query).get("conversation");
        if (inScope && (!channel || readable(channel))) {
          onOpen(view);
          return;
        }
      }
      revealDestination(destination, onOpen);
    },
    [choice, conversations, id, key, mode, onOpen, personal, space, terminalHandoff],
  );
  useShortcutHandler("app.previous_mode", () => {
    const previous = choice?.mode !== mode ? choice?.mode : choice.previous;
    switchMode(
      previous && previous !== mode ? previous : mode === "humans" ? "workbench" : "humans",
    );
  });
  return {
    mode,
    modeForSpace,
    switchMode,
    fallback,
    scope: key,
    terminalFocused: forced === "terminal",
    terminalHandoff,
  };
}
