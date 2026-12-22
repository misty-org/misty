import { Plus } from "lucide-react";
import { useMemo } from "react";
import { IconButton, TabStrip, type TabStripTab } from "@misty/ui";
import {
  activeLayoutView,
  dockLeaves,
  layoutTabs,
  pageOfRoute,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type WorkspaceView,
} from "@/features/app-windows";
import { WorkspaceTabIcon } from "./WorkspaceTabIcon";

const listPath = /^\/library\/?$|^\/spaces\/([^/]+)\/artifacts\/?$/;
const spaceOfRoute = /^\/spaces\/([^/]+)\//;

function libraryViews(layout: ReturnType<typeof useWorkspaceStore.getState>["layout"]) {
  return layoutTabs(layout).flatMap((tab) => {
    const view = activeLayoutView(tab);
    if (!view || view.placeholder || pageOfRoute(view.route) !== "library") return [];
    return [{ tab, view, paneId: dockLeaves(tab.root)[0]?.id ?? "" }];
  });
}

function newListRoute(route: string) {
  const space = spaceOfRoute.exec(route.split(/[?#]/)[0] ?? "")?.[1];
  return space ? `/spaces/${space}/artifacts` : "/library";
}

export function LibraryTabs(props: {
  activeViewId: string;
  onOpen(view: WorkspaceView): void;
  onClose(view: WorkspaceView, paneId: string): void;
}) {
  const layout = useWorkspaceStore((state) => state.layout);
  const entries = useMemo(() => libraryViews(layout), [layout]);
  const closable = entries.length > 1;
  const tabs: TabStripTab[] = entries.map(({ view }) => {
    const root = listPath.test(view.route.split(/[?#]/)[0] ?? "");
    const label = view.title || (root ? "Library" : "Untitled");
    return {
      id: view.id,
      label,
      icon: <WorkspaceTabIcon view={view} />,
      closeLabel: closable ? `Close ${label}` : undefined,
    };
  });
  const find = (id: string) => entries.find((entry) => entry.view.id === id);

  return (
    <TabStrip
      label="Library tabs"
      tabs={tabs}
      active={props.activeViewId}
      onSelect={(id) => {
        const entry = find(id);
        if (entry) props.onOpen(entry.view);
      }}
      onClose={(id) => {
        const entry = find(id);
        if (entry) props.onClose(entry.view, entry.paneId);
      }}
      after={
        <IconButton
          label="New tab"
          onClick={() => {
            const active = find(props.activeViewId)?.view;
            const route = newListRoute(active?.route ?? "/library");
            const surface = workspaceSurfaceFromRoute(route);
            if (!surface) return;
            props.onOpen(useWorkspaceStore.getState().addSurface({ ...surface, route }));
          }}
        >
          <Plus />
        </IconButton>
      }
    />
  );
}
