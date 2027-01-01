import { isPrivateAudience } from "@features/spaces";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef } from "react";
import {
  activeLayoutView,
  allLayoutViews,
  pageOfRoute,
  spaceOfRoute,
  spaceWindow,
  useSpaceWindowStore,
  useWorkspaceStore,
  type WorkspaceView,
} from "@app/windows";
import { spaceChatPath, useSpaceConversationList } from "@features/spaces";
import { useShortcutHandler } from "@features/settings/shortcuts";
import {
  dedicatedMode,
  globalPagePath,
  globalScopeKey,
  useNavigationOwner,
  type ShellMode,
} from "@app/shell/shellModes";
import { revealDestination, revealPage, type RailSection } from "@app/shell/pageDestinations";
import { setSocialView, useSocialView, type ChatsViewMode } from "./pageSpaceContext";

type Open = (tab: WorkspaceView) => void;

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

export function useShellNavigation(onOpen: Open) {
  const { account, profile, windowId } = useNavigationOwner();
  const id = useSpaceWindowStore((s) => s.identity.spaceId);
  const scope = globalScopeKey(account, profile, windowId);
  const currentScope = useRef<string | null>(scope);
  useLayoutEffect(() => {
    currentScope.current = scope;
    return () => {
      currentScope.current = null;
    };
  }, [scope]);

  const activeRoute = useWorkspaceStore((s) => activeLayoutView(s.layout)?.route ?? "");
  const lastRoute = useRef("");
  if (activeRoute) lastRoute.current = activeRoute;
  const route = activeRoute || lastRoute.current;
  const social = useSocialView(id);
  const routeSpaceId = spaceOfRoute(route);
  const convId = new URLSearchParams(route.split("?")[1]?.split("#")[0] ?? "").get("conversation");
  const conversations = useSpaceConversationList(id ?? "").data;
  const direct = conversations?.some((c) => c.id === convId && isPrivateAudience(c)) ?? false;
  const mode: ShellMode = dedicatedMode(route) ?? "workbench";
  const path = route.split(/[?#]/)[0] ?? "";
  const section: RailSection = pageOfRoute(route);
  const fallback = globalPagePath("workbench");
  const messages = path === "/chats" || path.startsWith("/chats/");

  // Social opens again at the kind of conversation that was open in this Space.
  useEffect(() => {
    if (section !== "chats" || (convId && !conversations)) return;
    if (messages) setSocialView(social.key, "dms");
    else if (routeSpaceId === id) setSocialView(social.key, direct ? "dms" : "channels");
  }, [conversations, convId, direct, id, messages, routeSpaceId, section, social.key]);

  const openSurface = useCallback(
    (next: ShellMode) => {
      const state = useWorkspaceStore.getState();
      const identity = spaceWindow();
      if (currentScope.current !== scope || id !== identity.spaceId || state.side !== identity.key)
        return;
      const destination = surfaceDestination(next, id, social.view);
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
      } else {
        const lastBuild = allLayoutViews(state.layout)
          .filter(
            (view) =>
              !view.placeholder &&
              (pageOfRoute(view.route) === "work" || pageOfRoute(view.route) === "bots"),
          )
          .sort((a, b) => b.lastFocusedAt - a.lastFocusedAt)[0];
        if (lastBuild) onOpen(lastBuild);
        else revealPage(destination, onOpen);
      }
    },
    [id, onOpen, scope, social.view],
  );

  const setChatsView = useCallback(
    (next: ChatsViewMode) => {
      setSocialView(social.key, next);
      revealDestination(surfaceDestination("humans", id, next), onOpen, true);
    },
    [id, onOpen, social.key],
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

  const chatsView: ChatsViewMode = messages ? "dms" : social.view;

  return useMemo(
    () => ({
      mode,
      section,
      chatsView,
      setChatsView,
      openSurface,
      fallback,
      scope,
    }),
    [chatsView, fallback, mode, openSurface, scope, section, setChatsView],
  );
}
