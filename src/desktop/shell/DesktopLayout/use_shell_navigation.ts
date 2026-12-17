import { useCallback, useEffect, useLayoutEffect, useMemo, useRef } from "react";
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
  globalPagePath,
  globalScopeKey,
  lastSocialSection,
  socialSectionKey,
  useNavigationOwner,
  type ShellMode,
} from "./shell_modes";

import { createTerminalHandoff } from "./terminal_handoff";

type Open = (tab: WorkspaceView) => void;

export function surfaceDestination(target: ShellMode, id: string | null, personal: boolean) {
  if (target === "terminal") return globalPagePath("terminal");
  if (target === "humans") return !id || personal ? "/home/friends" : spaceChatPath(id);
  return globalPagePath("workbench");
}

// Keep each surface's pane alive. Never repurpose an editor, a draft or a terminal as a shortcut.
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
  const scope = globalScopeKey(account, profile, windowId);
  const currentScope = useRef<string | null>(scope);
  const terminalHandoff = useMemo(() => createTerminalHandoff(scope), [scope]);
  useLayoutEffect(() => {
    currentScope.current = scope;
    return () => {
      currentScope.current = null;
    };
  }, [scope]);

  const route = useWorkspaceStore((s) => activeLayoutView(s.layout)?.route ?? "");
  const conversations = useSpaceConversationList(personal ? "" : (id ?? "")).data;
  const mode: ShellMode = dedicatedMode(route) ?? "workbench";
  const fallback = globalPagePath("workbench");

  useEffect(() => {
    if (!account) return;
    const path = route.split(/[?#]/)[0] ?? "";
    const socialKey = socialSectionKey(account, profile, personal ? null : id);
    if (
      path === "/home/library" ||
      /^\/spaces\/[^/]+\/(?:artifacts|docs|slides|sheets|canvas|whiteboard)(?:\/|$)/.test(path)
    ) {
      lastSocialSection.set(socialKey, "library");
    } else if (
      path === "/home" ||
      path === "/home/friends" ||
      path.startsWith("/home/messages/") ||
      /^\/spaces\/[^/]+\/(?:social|chat|voice)(?:\/|$)/.test(path)
    ) {
      lastSocialSection.set(socialKey, "chats");
    }
  }, [account, profile, personal, id, route]);

  const openSurface = useCallback(
    (next: ShellMode) => {
      const state = useWorkspaceStore.getState();
      const identity = spaceWindow();
      if (
        currentScope.current !== scope ||
        id !== identity.spaceId ||
        state.side !== identity.key ||
        (id && space?.id !== id)
      )
        return;
      const active = activeLayoutView(state.layout);
      const destination = surfaceDestination(next, id, personal);
      if (next !== mode) {
        terminalHandoff.switchMode(mode, next, () => {
          const latest = useWorkspaceStore.getState();
          return (
            currentScope.current === scope &&
            latest.side === identity.key &&
            Boolean(active) &&
            !dockLeaves(latest.layout.root).some((pane) => pane.activeViewId === active?.id)
          );
        });
      }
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
      revealDestination(destination, onOpen, next === "workbench");
    },
    [conversations, id, mode, onOpen, personal, scope, space, terminalHandoff],
  );

  useShortcutHandler("app.previous_mode", () => {
    const state = useWorkspaceStore.getState();
    const active = activeLayoutView(state.layout);
    const previous = allLayoutViews(state.layout)
      .filter((view) => !view.placeholder && view.id !== active?.id)
      .sort((a, b) => b.lastFocusedAt - a.lastFocusedAt)[0];
    if (previous) {
      onOpen(previous);
      return;
    }
    openSurface(mode === "humans" ? "workbench" : "humans");
  });

  return {
    mode,
    openSurface,
    fallback,
    scope,
    terminalFocused: mode === "terminal",
    terminalHandoff,
  };
}
