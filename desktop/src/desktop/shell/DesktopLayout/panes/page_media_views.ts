import { useMemo } from "react";
import { useAgentBrowser } from "@/features/agents";
import { useWorkspaceStore, workspaceTabsById, type WorkspaceView } from "@/features/app-windows";
import {
  pageLabel,
  showTab,
  useBrowserTabs,
  useLivePages,
  usePageMedia,
  type PlayingPage,
} from "@/features/browser";
import { globalPagePath } from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { openWorkspaceRoute } from "@/desktop/shell/DesktopLayout/navbar/space_navigation";

export interface PlayingSource {
  page: PlayingPage;
  view?: WorkspaceView;
  name: string;
  site?: { url: string; icon?: string };
  /** Brings up a page that has no window view of its own, such as one of the Browser's tabs. */
  show?(onOpen: (view: WorkspaceView) => void): void;
}

function routeParts(route: string) {
  return new URL(route, "https://misty.local").pathname
    .split("/")
    .filter(Boolean)
    .map((part) => {
      try {
        return decodeURIComponent(part);
      } catch {
        return "";
      }
    });
}

export function usePlayingSources(): PlayingSource[] {
  const pages = usePageMedia((state) => state.pages);
  const agentTabs = useAgentBrowser((state) => state.tabs);
  const live = useLivePages();
  const webTabs = useBrowserTabs((state) => state.tabs);
  const layout = useWorkspaceStore((state) => state.layout);
  const asides = useWorkspaceStore((state) => state.asides);
  return useMemo(() => {
    const views = [...workspaceTabsById({ layout, asides }).values()].filter(
      (view) => !view.placeholder,
    );
    const routed = views.map((view) => ({ view, parts: routeParts(view.route) }));
    const sources: PlayingSource[] = [];
    for (const page of Object.values(pages)) {
      if (page.kind === "app") {
        const found = routed.find(
          ({ parts }) =>
            parts[2] === "app" &&
            parts[3] === page.appId &&
            (!page.spaceId || parts[1] === page.spaceId),
        )?.view;
        if (found) sources.push({ page, view: found, name: found.title });
        continue;
      }
      const scope = Object.entries(agentTabs).find(([, tab]) => tab.viewId === page.id)?.[0];
      if (!scope) {
        const own = Object.entries(live).find(([, item]) => item.view === page.id)?.[0];
        const webTab = webTabs.find((item) => item.id === own);
        if (!webTab) continue;
        sources.push({
          page,
          name: pageLabel(webTab.url, webTab.title),
          site: webTab.url ? { url: webTab.url, icon: webTab.icon } : undefined,
          show: (onOpen) => {
            showTab(webTab.id);
            openWorkspaceRoute(globalPagePath("browser"), onOpen);
          },
        });
        continue;
      }
      const tab = agentTabs[scope]!;
      sources.push({
        page,
        name: pageLabel(tab.url, tab.title),
        site: tab.url ? { url: tab.url } : undefined,
      });
    }
    return sources;
  }, [pages, agentTabs, layout, asides, live, webTabs]);
}
