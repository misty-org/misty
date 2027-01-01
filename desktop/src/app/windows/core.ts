export * from "./panes/dockSizes";
export * from "./panes/dockTree";
export * from "./tabs/workspaceViews";
export * from "./panes/paneNavigation";
export * from "./tabs/routeSurface";
export * from "./tabs/useWorkspaceStore";
export * from "./tabs/useWorkspaceViewTitle";
export * from "./tabs/workspaceDefaultView";
export * from "./tabs/workspaceViewOperations";
export * from "./tabs/WorkspaceViewRouteScope";
export {
  ambientMusic,
  AMBIENT_TRACKS,
  type AmbientMusicState,
  type AmbientTrackId,
} from "./settings/ambientMusic";
export {
  readWallpaperEffects,
  WALLPAPER_GALLERY,
  WALLPAPER_PATTERNS,
  wallpaperEffectsChangedEvent,
  type WallpaperEffects,
} from "./settings/appearanceExtras";
export { readTypographyPrefs, typographyChangedEvent } from "./settings/typographyPrefs";
