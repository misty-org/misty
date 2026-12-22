import { isPrivateAudience } from "@/features/spaces/api/channel_audience";
import { useCallback, useEffect, useLayoutEffect, useRef } from "react";
import {
  activeLayoutView,
  allLayoutPanes,
  allLayoutViews,
  pageOfRoute,
  spaceWindow,
  useSpaceWindowStore,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type MistyPage,
  type WorkspaceView,
} from "@/features/app-windows";
import {
  spaceChatPath,
  useSpaceConversationList,
  useSpacesStore,
  useWindowSpace,
} from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import {
  dedicatedMode,
  globalPagePath,
  globalScopeKey,
  isLibraryRoute,
  lastSocialSection,
  socialSectionKey,
  useNavigationOwner,
  type ShellMode,
} from "./shell_modes";
import {
  pageContextKey,
  updatePageSpaceContext,
  usePageSpaceContext,
  type ChatsViewMode,
} from "./page_space_context";

export type RailSection = MistyPage;

type Open = (tab: WorkspaceView) => void;

function spaceIdFromRoute(route: string): string | null {
  const match = /^\/spaces\/([^/]+)(?:\/|$)/.exec(route.split(/[?#]/)[0] ?? "");
  if (!match) return null;
  try {
    return decodeURIComponent(match[1]!);
  } catch {
    return null;
  }
}

export function surfaceDestination(
  target: ShellMode,
  id: string | null,
  chatsView: ChatsViewMode = "channels",
) {
  if (target === "humans") {
    if (chatsView === "dms") return "/chats";
    return id ? spaceChatPath(id) : "/chats";
  }
  return globalPagePath("workbench");
}

export function revealDestination(route: string, onOpen: Open, matchSection = false) {
  const store = useWorkspaceStore.getState();
  if (store.side !== spaceWindow().key) return;
  const page = pageOfRoute(route);
  const inSection = (view: WorkspaceView) => {
    if (view.placeholder || pageOfRoute(view.route) !== page) return false;
    const path = view.route.split(/[?#]/)[0]!;
    return (
      view.route === route || (matchSection && (path === route || path.startsWith(route + "/")))
    );
  };
  const open = allLayoutViews(store.layout)
    .filter(inSection)
    .sort((a, b) => b.lastFocusedAt - a.lastFocusedAt)[0];
  if (open) {
    onOpen(open);
    return;
  }
  // Return to where this part of the page was left, such as the last direct message.
  const left = allLayoutPanes(store.layout)
    .flatMap((pane) => pane.history?.entries ?? [])
    .filter(inSection)
    .at(-1);
  const target = left?.route ?? route;
  const request = workspaceSurfaceFromRoute(target);
  if (request) onOpen(store.openSurface({ ...request, route: target }));
}

/** Goes back to a page as it was left, or opens its first view. */
export function revealPage(route: string, onOpen: Open) {
  const store = useWorkspaceStore.getState();
  if (store.side !== spaceWindow().key) return;
  const page = pageOfRoute(route);
  const inRoom = (view: WorkspaceView) =>
    page === "library" &&
    /^\/spaces\/[^/]+\/(?:docs|slides|sheets|canvas|whiteboard)\//.test(
      view.route.split(/[?#]/)[0] ?? "",
    );
  const open = allLayoutViews(store.layout)
    .filter((view) => !view.placeholder && pageOfRoute(view.route) === page && !inRoom(view))
    .sort((a, b) => b.lastFocusedAt - a.lastFocusedAt)[0];
  if (open) onOpen(open);
  else revealDestination(route, onOpen);
}

export function useShellNavigation(onOpen: Open) {
  const { account, profile, windowId } = useNavigationOwner();
  const space = useWindowSpace();
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const scope = globalScopeKey(account, profile, windowId);
  const currentScope = useRef<string | null>(scope);
  useLayoutEffect(() => {
    currentScope.current = scope;
    return () => {
      currentScope.current = null;
    };
  }, [scope]);

  const route = useWorkspaceStore((s) => activeLayoutView(s.layout)?.route ?? "");
  const pageContext = usePageSpaceContext();
  const contextKey = account ? pageContextKey(account, profile, windowId) : "";
  const defaultSpaceId = useSpacesStore((s) => s.spaces[0]?.id ?? null);
  const routeSpaceId = spaceIdFromRoute(route);
  const convId = new URLSearchParams(route.split("?")[1]?.split("#")[0] ?? "").get("conversation");
  const conversations = useSpaceConversationList(routeSpaceId ?? id ?? "").data;
  const direct = conversations?.some((c) => c.id === convId && isPrivateAudience(c)) ?? false;
  const mode: ShellMode = dedicatedMode(route) ?? "workbench";
  const path = route.split(/[?#]/)[0] ?? "";
  const section: RailSection = pageOfRoute(route);
  const fallback = globalPagePath("workbench");

  const lastSyncedRoute = useRef("");
  useEffect(() => {
    if (!contextKey || !route || route === lastSyncedRoute.current) return;
    if (convId && !conversations) return;
    lastSyncedRoute.current = route;
    if (section === "chats") {
      if (path === "/chats" || path.startsWith("/chats/")) {
        updatePageSpaceContext(contextKey, { chatsView: "dms" });
      } else if (routeSpaceId) {
        updatePageSpaceContext(contextKey, {
          chatsSpaceId: routeSpaceId,
          chatsView: direct ? "dms" : "channels",
        });
      }
    } else if (section === "library" && routeSpaceId) {
      updatePageSpaceContext(contextKey, { librarySpaceId: routeSpaceId });
    }
  }, [contextKey, conversations, convId, direct, path, route, routeSpaceId, section]);

  useEffect(() => {
    if (!account) return;
    const socialKey = socialSectionKey(account, profile, routeSpaceId ?? id);
    if (isLibraryRoute(route)) {
      lastSocialSection.set(socialKey, "library");
    } else if (mode === "humans") {
      lastSocialSection.set(socialKey, "chats");
    }
  }, [account, profile, id, mode, route, routeSpaceId]);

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
      const chatSpace = pageContext.chatsSpaceId ?? defaultSpaceId;
      const destination =
        next === "humans"
          ? surfaceDestination("humans", chatSpace, pageContext.chatsView)
          : surfaceDestination(next, id);
      if (next === "humans") {
        const spaceHome = destination.split("/").slice(0, 3).join("/");
        const chats = allLayoutViews(state.layout).some(
          (view) =>
            !view.placeholder &&
            pageOfRoute(view.route) === "chats" &&
            (view.route === spaceHome || view.route.startsWith(spaceHome + "/")),
        );
        if (chats) revealPage(destination, onOpen);
        else revealDestination(destination, onOpen);
      } else revealPage(destination, onOpen);
    },
    [defaultSpaceId, id, onOpen, pageContext.chatsSpaceId, pageContext.chatsView, scope, space],
  );

  const setChatsView = useCallback(
    (next: ChatsViewMode) => {
      if (contextKey) updatePageSpaceContext(contextKey, { chatsView: next });
      const chatSpace = pageContext.chatsSpaceId ?? defaultSpaceId;
      revealDestination(
        next === "dms" ? "/chats" : chatSpace ? spaceChatPath(chatSpace) : "/chats",
        onOpen,
        true,
      );
    },
    [contextKey, defaultSpaceId, onOpen, pageContext.chatsSpaceId],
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

  const chatsView: ChatsViewMode =
    path === "/chats" || path.startsWith("/chats/") ? "dms" : pageContext.chatsView;

  return {
    mode,
    section,
    chatsView,
    setChatsView,
    pageContext,
    openSurface,
    fallback,
    scope,
  };
}
