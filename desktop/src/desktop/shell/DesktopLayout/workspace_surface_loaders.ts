export const loadSpaceSurface = () =>
  import("@/features/spaces/overview/SpaceWorkspaceSurface").then((module) => ({
    default: module.SpaceWorkspaceSurface,
  }));
