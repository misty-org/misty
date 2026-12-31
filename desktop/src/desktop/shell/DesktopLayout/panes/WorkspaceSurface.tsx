import { lazy, Suspense, useMemo } from "react";
import {
  allLayoutViews,
  desktopPageFromRoute,
  pageOfRoute,
  sameTabStrip,
  useSpaceWindowStore,
  useWorkspaceStore,
  WorkspaceViewRouteScope,
  type MistyPage,
  type WorkspaceView,
} from "@/features/app-windows";
import { RenderErrorBoundary } from "@/desktop/shell/RenderErrorBoundary";
import { BotIcon, WaitingAgents, type WaitingAgentSuggestion } from "@misty-ui/desktop";
import { NoSpaces, useSpacesStore } from "@/features/spaces";
import { useBotsStore } from "@/features/sessions";
import { requestOpenRoute } from "@/shared/lib/openRoute";
import { botsPath } from "@/desktop/shell/DesktopLayout/bots/botChats";
import {
  buildThreadPath,
  useBuildThreads,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { engineIcon } from "@/desktop/shell/DesktopLayout/build-page/workspaces/WorkspaceEngineIcon";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shellModes";
import { loadSpaceSurface } from "./workspaceSurfaceLoaders";
import { ShellPage } from "@/desktop/shell/DesktopLayout/ShellPage";
import { useTabFaces } from "./UseTabFaces";

const DirectMessagesPage = lazy(
  () => import("@/desktop/shell/DesktopLayout/navbar/DirectMessagesPage"),
);
const SpaceWorkspaceSurface = lazy(loadSpaceSurface);

export function WorkspaceSurface({ tab }: { tab: WorkspaceView }) {
  const page = desktopPageFromRoute(tab.route);
  if (tab.placeholder) return <EmptyWorkspacePane />;
  const commit = tab.fresh
    ? () => useWorkspaceStore.getState().commitPlaceholder(tab.id)
    : undefined;
  return (
    <RenderErrorBoundary key={`${tab.id}:${tab.surfaceId}`} scope="tab">
      <div className="contents" onInputCapture={commit} onClickCapture={commit}>
        <WorkspaceViewRouteScope tab={tab}>
          <Suspense fallback={null}>
            {page ? (
              <ShellPage tab={tab} page={page} />
            ) : tab.surfaceId === "chats" ? (
              <DirectMessagesPage tab={tab} />
            ) : tab.surfaceId === "space" ? (
              <SpaceWorkspaceSurface tab={tab} />
            ) : (
              <EmptyWorkspacePane />
            )}
          </Suspense>
        </WorkspaceViewRouteScope>
      </div>
    </RenderErrorBoundary>
  );
}

const PAGE_NAMES: Record<MistyPage, string> = {
  work: "Build",
  bots: "Bots",
  automations: "Automations",
  browser: "Browser",
  files: "Files",
  calendar: "Calendar",
  tasks: "Tasks",
  chats: "Social",
  library: "Library",
  hub: "Hub",
};

function useRecentWaitingSuggestions(): WaitingAgentSuggestion[] {
  const { account, profile, windowId } = useNavigationOwner();
  const scope = globalScopeKey(account, profile, windowId);
  const spaceId = useSpaceWindowStore((state) => state.identity.spaceId) ?? "";
  const faceOf = useTabFaces(scope, spaceId);
  const closedItems = useWorkspaceStore((state) => state.closedItems);
  const layout = useWorkspaceStore((state) => state.layout);
  const threads = useBuildThreads(scope);
  const botsById = useBotsStore((state) => state.botsById);

  return useMemo(() => {
    const seen = new Set<string>();
    const ranked: Array<{ at: number; item: WaitingAgentSuggestion }> = [];

    closedItems.forEach((closed, index) => {
      const route = closed.view.route;
      if (!route || route === "/new" || closed.view.placeholder || seen.has(route)) return;
      const page = pageOfRoute(route);
      if (!sameTabStrip(page, "work")) return;
      seen.add(route);
      const face = faceOf(closed.view);
      ranked.push({
        at: closed.closedAt ?? closed.view.lastFocusedAt ?? 0,
        item: {
          id: `closed:${closed.view.id}:${index}`,
          label: closed.tab?.title?.trim() || face.label,
          detail: PAGE_NAMES[page],
          icon: face.icon,
          onSelect: () => {
            const restored = useWorkspaceStore.getState().reopenClosedView(index);
            if (restored) requestOpenRoute(restored.route);
          },
        },
      });
    });

    for (const view of allLayoutViews(layout)) {
      if (view.placeholder || !view.route || view.route === "/new" || seen.has(view.route)) {
        continue;
      }
      const page = pageOfRoute(view.route);
      if (!sameTabStrip(page, "work")) continue;
      seen.add(view.route);
      const face = faceOf(view);
      ranked.push({
        at: view.lastFocusedAt ?? 0,
        item: {
          id: `open:${view.id}`,
          label: face.label,
          detail: PAGE_NAMES[page],
          icon: face.icon,
          onSelect: () => {
            useWorkspaceStore.getState().focusView(view.id);
            requestOpenRoute(view.route);
          },
        },
      });
    }

    ranked.sort((a, b) => b.at - a.at);
    const picked = ranked.slice(0, 3).map((entry) => entry.item);

    if (picked.length < 3) {
      for (const thread of threads) {
        if (picked.length >= 3) break;
        const route = buildThreadPath(thread.id);
        if (seen.has(route)) continue;
        seen.add(route);
        picked.push({
          id: `thread:${thread.id}`,
          label: thread.title,
          detail: "Build",
          icon: engineIcon(thread.engine),
          onSelect: () => requestOpenRoute(route),
        });
      }
    }

    if (picked.length < 3) {
      for (const bot of Object.values(botsById)) {
        if (picked.length >= 3) break;
        if (bot.archived) continue;
        const route = botsPath({ bot: bot.botId });
        if (seen.has(route)) continue;
        seen.add(route);
        picked.push({
          id: `bot:${bot.botId}`,
          label: bot.name,
          detail: "Bots",
          icon: <BotIcon seed={bot.botId} variant={bot.avatar || undefined} className="size-4" />,
          onSelect: () => requestOpenRoute(route),
        });
      }
    }

    return picked;
  }, [botsById, closedItems, faceOf, layout, threads]);
}

export function EmptyWorkspacePane() {
  const noSpace = useSpacesStore((state) => state.snapshotReady && !state.spaces.length);
  const suggestions = useRecentWaitingSuggestions();
  if (noSpace) return <NoSpaces />;
  return <WaitingAgents className="h-full" suggestions={suggestions} />;
}
