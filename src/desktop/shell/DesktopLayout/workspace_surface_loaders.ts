import type { WorkspaceView } from "@/features/app-windows";

export const loadSpaceSurface = () =>
  import("@/features/spaces/overview/SpaceWorkspaceSurface").then((module) => ({
    default: module.SpaceWorkspaceSurface,
  }));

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
  }
}
