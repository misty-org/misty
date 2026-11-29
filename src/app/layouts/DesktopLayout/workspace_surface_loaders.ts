import type { WorkspaceView } from "@/features/app-windows";

export const loadSpaceSurface = () =>
  import("@/features/spaces/overview/SpaceWorkspaceSurface").then((module) => ({
    default: module.SpaceWorkspaceSurface,
  }));
export const loadAgentsSurface = () => import("@/features/agents/page/AgentsPage");
export const loadDirectSurface = () =>
  import("@/features/direct/DirectSurface").then((module) => ({ default: module.DirectSurface }));
export const loadWebSurface = () =>
  import("./WebTabSurface").then((module) => ({ default: module.WebTabSurface }));

const settle = (loading: Promise<unknown>) => void loading.catch(() => undefined);

export function preloadWorkspaceSurface(view: WorkspaceView): void {
  if (view.placeholder) return;
  if (view.surfaceId === "space") {
    settle(loadSpaceSurface());
    const section = view.route.split(/[?#]/)[0].split("/")[3];
    if (section)
      settle(
        import("@/features/spaces/overview/SpaceSectionView").then((module) =>
          module.preloadSpaceSection(section),
        ),
      );
  } else if (view.surfaceId === "agents") settle(loadAgentsSurface());
  else if (view.surfaceId === "direct") settle(loadDirectSurface());
  else if (view.surfaceId === "browser") settle(loadWebSurface());
}
