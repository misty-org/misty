import { useEffect, useRef, type RefObject } from "react";
import {
  activeLayoutView,
  spaceWindow,
  allLayoutViews,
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

export function spaceLanding(
  spaceId: string,
  views: WorkspaceView[],
  channels: SpaceConversation[] | undefined,
) {
  const base = `/spaces/${encodeURIComponent(spaceId)}`;
  for (const view of views) {
    if (view.placeholder || !workspaceSurfaceFromRoute(view.route)) continue;
    const [path, query] = view.route.split("?");
    if (!path.startsWith("/spaces/")) return view;
    if (path === base || path.startsWith(`${base}/`)) {
      const channelId = path.startsWith(`${base}/voice/`)
        ? path.slice(`${base}/voice/`.length)
        : new URLSearchParams(query).get("conversation");
      if (channelId) {
        if (!channels) return undefined;
        const channel = channels.find((item) => item.id === channelId);
        if (!channel || channel.readable === false) continue;
      }
    }
    return view;
  }
  return null;
}

export function useSpaceLanding(
  spaceId: string | undefined,
  open: (view: WorkspaceView) => void,
  _personal = false,
  signedIn = true,
  initialRoute?: string,
  pendingWindowRouteRef?: RefObject<string | null>,
) {
  const side = useWorkspaceStore((state) => state.side);
  const channels = useSpaceConversationList(spaceId ?? "");
  const entered = useRef<string | undefined>(undefined);
  const pending = useRef<{ spaceId: string; view: WorkspaceView | null } | null>(null);

  useEffect(() => {
    if (!signedIn) {
      entered.current = undefined;
      pending.current = null;
      return;
    }
    const pinnedNewWindowRoute = pendingWindowRouteRef?.current ?? null;
    if (pinnedNewWindowRoute) {
      const { layout } = useWorkspaceStore.getState();
      const active = activeLayoutView(layout);
      if (active?.route !== pinnedNewWindowRoute) {
        openWorkspaceRoute(pinnedNewWindowRoute, open);
      }
      if (spaceId && side === spaceId) {
        entered.current = spaceId;
        pending.current = null;
        pendingWindowRouteRef!.current = null;
      } else if (!spaceWindow().spaceId && side === "none") {
        entered.current = side;
        pending.current = null;
      }
      return;
    }
    if (!spaceWindow().spaceId && side === "none") {
      if (entered.current === side) return;
      entered.current = side;
      pending.current = null;
      const { layout } = useWorkspaceStore.getState();
      const active = activeLayoutView(layout);
      if (!active) {
        const saved = allLayoutViews(layout).find(
          (view) => !view.placeholder && (view.surfaceId === "work" || view.surfaceId === "chats"),
        );
        if (saved) open(saved);
        else openWorkspaceRoute(initialRoute ?? "/build", open);
      }
      return;
    }
    if (!spaceId || side !== spaceId) {
      entered.current = undefined;
      pending.current = null;
      return;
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
    const target = spaceLanding(spaceId, views, channels.data);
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
    initialRoute,
    pendingWindowRouteRef,
  ]);
}
