export * from "./panes/dock_sizes";
export * from "./panes/dock_tree";
export * from "./tabs/workspace_views";
export * from "./panes/pane_navigation";
export * from "./tabs/route_surface";
export * from "./tabs/use_workspace_store";
export * from "./tabs/use_workspace_view_title";
export * from "./tabs/workspace_default_view";
export * from "./tabs/workspace_view_operations";
export * from "./tabs/WorkspaceViewRouteScope";
export {
  ambientMusic,
  AMBIENT_TRACKS,
  type AmbientMusicState,
  type AmbientTrackId,
} from "./settings/ambient_music";
export {
  readWallpaperEffects,
  WALLPAPER_GALLERY,
  WALLPAPER_PATTERNS,
  wallpaperEffectsChangedEvent,
  type WallpaperEffects,
} from "./settings/appearance_extras";
export { readTypographyPrefs, typographyChangedEvent } from "./settings/typography_prefs";
