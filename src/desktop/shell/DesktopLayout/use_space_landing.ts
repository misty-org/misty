import { useEffect, useRef } from "react";
import {
  activeLayoutView,
  spaceWindow,
  allLayoutViews,
  mapLayoutViews,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type WorkspaceView,
} from "@/features/app-windows";
import {
  spaceTasksPath,
  useSpaceConversationList,
  type SpaceConversation,
} from "@/features/spaces";
import { openWorkspaceRoute } from "./space_navigation";

export function personalChannelRoute(spaceId: string, route: string) {
  const base = "/spaces/" + encodeURIComponent(spaceId);
  const path = route.split(/[?#]/)[0];
  if (path === base) return true;
  if (!path.startsWith(base + "/")) return false;
  const section = path.slice(base.length + 1).split("/")[0];
  if (section === "social" && new URLSearchParams(route.split("?")[1]).has("conversation"))
    return false;
  return [
    "",
    "chat",
    "home",
    "social",
    "voice",
    "channels",
    "agents",
    "members",
    "settings",
  ].includes(section);
}

export function spaceLanding(
  spaceId: string,
  views: WorkspaceView[],
  channels: SpaceConversation[] | undefined,
  personal = false,
) {
  const base = `/spaces/${encodeURIComponent(spaceId)}`;
  for (const view of views) {
    if (
      view.placeholder ||
      (!personal && view.surfaceId === "home") ||
      (personal && personalChannelRoute(spaceId, view.route)) ||
      !workspaceSurfaceFromRoute(view.route)
    )
      continue;
    const [path, query] = view.route.split("?");
    if (!path.startsWith("/spaces/")) return view;
    if (path !== base && !path.startsWith(`${base}/`)) continue;
    const channelId = path.startsWith(`${base}/voice/`)
      ? path.slice(`${base}/voice/`.length)
      : new URLSearchParams(query).get("conversation");
    if (channelId) {
      if (!channels && personal) return view;
      if (!channels) return undefined;
      const channel = channels.find((item) => item.id === channelId);
      if (!channel || channel.readable === false || channel.archived_at) continue;
    }
    return view;
  }
  return null;
}

export function useSpaceLanding(
  spaceId: string | undefined,
  open: (view: WorkspaceView) => void,
  personal = false,
  signedIn = true,
  initialRoute?: string,
) {
  const side = useWorkspaceStore((state) => state.side);
  const channels = useSpaceConversationList(personal ? "" : (spaceId ?? ""));
  const hasLegacyTabs = useWorkspaceStore(
    (state) =>
      personal &&
      !!spaceId &&
      state.side === spaceId &&
      allLayoutViews(state.layout).some((view) => personalChannelRoute(spaceId, view.route)),
  );
  const entered = useRef<string | undefined>(undefined);
  const pending = useRef<{ spaceId: string; view: WorkspaceView | null } | null>(null);

  useEffect(() => {
    if (!signedIn) {
      entered.current = undefined;
      pending.current = null;
      return;
    }
    if (!spaceWindow().spaceId && side === "none") {
      if (entered.current === side) return;
      entered.current = side;
      pending.current = null;
      const { layout } = useWorkspaceStore.getState();
      const active = activeLayoutView(layout);
      if (!active) {
        const saved = allLayoutViews(layout).find((view) => view.surfaceId === "home");
        if (saved) open(saved);
        else openWorkspaceRoute(initialRoute ?? "/home", open);
      }
      return;
    }
    if (!spaceId || side !== spaceId) {
      entered.current = undefined;
      pending.current = null;
      return;
    }
    if (hasLegacyTabs && personal && useWorkspaceStore.getState().side === spaceId) {
      const home = workspaceSurfaceFromRoute("/home");
      if (home) {
        const { layout } = useWorkspaceStore.getState();
        const next = mapLayoutViews(layout, (view) =>
          personalChannelRoute(spaceId, view.route)
            ? {
                ...view,
                route: home.route,
                title: home.title,
                surfaceId: home.surfaceId,
                groupKey: home.groupKey,
                state: {},
              }
            : view,
        );
        useWorkspaceStore.setState({ layout: next });
        const current = activeLayoutView(next);
        if (current?.surfaceId === "home") open(current);
      }
    }
    if (entered.current === spaceId) return;
    const { layout } = useWorkspaceStore.getState();
    const active = activeLayoutView(layout);
    const waiting = pending.current;
    if (
      waiting?.spaceId === spaceId &&
      (waiting.view?.id !== active?.id || waiting.view?.route !== active?.route)
    ) {
      entered.current = spaceId;
      pending.current = null;
      return;
    }
    const views = allLayoutViews(layout)
      .filter((item) => item.id !== active?.id)
      .sort((a, b) => b.lastFocusedAt - a.lastFocusedAt);
    if (active) views.unshift(active);
    const target = spaceLanding(spaceId, views, channels.data, personal);
    if (target === undefined && !channels.error) {
      pending.current = { spaceId, view: active };
      return;
    }
    pending.current = null;
    entered.current = spaceId;
    if (!target) openWorkspaceRoute(initialRoute ?? spaceTasksPath(spaceId), open);
    else if (target && target.id !== active?.id) open(target);
  }, [
    signedIn,
    spaceId,
    side,
    channels.data,
    channels.error,
    open,
    personal,
    hasLegacyTabs,
    initialRoute,
  ]);
}
