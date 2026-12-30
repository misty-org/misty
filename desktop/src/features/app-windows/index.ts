export * from "./panes/dock_sizes";
export * from "./panes/dock_tree";
export * from "./panes/layout_tabs";
export * from "./tabs/workspace_views";
export * from "./panes/pane_navigation";
export * from "./tabs/account_scope";
export * from "./profiles/profile_window";
export * from "./tabs/space_window";
export * from "./tabs/route_surface";
export { enterSpaceOfRoute, spaceOfRoute } from "./tabs/route_space";
export * from "./tabs/pages";
export { useWindowDockingLayout } from "./panes/use_window_docking_layout";
export * from "./tabs/use_workspace_store";
export { closedItemViews, type ClosedWorkspaceItem } from "./tabs/closed_workspace_items";
export { useFocusedPaneHistory } from "./panes/use_focused_pane_history";
export { paneHistoryEntries } from "./panes/pane_history";
export { pressAsksForNewTab } from "./tabs/new_tab_press";
export { useFocusedPageTravel, useReportPageTravel } from "./panes/page_travel";
export * from "./tabs/use_workspace_view_title";
export * from "./tabs/workspace_default_view";
export * from "./tabs/workspace_view_operations";
export * from "./tabs/WorkspaceViewRouteScope";

export { StablePaneLayout } from "./panes/StablePaneLayout";
export { dockLeaves, dockTreeViews } from "./panes/dock_tree";
export {
  activeLayoutView,
  allLayoutPanes,
  allLayoutViews,
  isEmptyTab,
  layoutTabs,
  mapLayoutViews,
  paneViewLabel,
  tabLabel,
  workspaceTabsById,
} from "./panes/layout_tabs";
export { useDockingMode } from "./panes/docking_mode";
export { liftPanePresentation } from "./panes/pane_drag_presentation";
export { panePlacement } from "./panes/pane_placement";
export { usePaneSwapMode, type PaneSwapDirection } from "./panes/pane_swap_mode";
export {
  closeWindow,
  consumePendingNewWindowRoute,
  currentProfile,
  currentWindowId,
  firstProfileId,
  isHostWindow,
  isLinkTargetWindow,
  onHostWindow,
  openNewWindow,
  openRouteInNewWindow,
  useProfileWindowStore,
  type ProfileEntry,
} from "./profiles/profile_window";
export { UnsavedQuitGuard } from "./recovery/UnsavedQuitGuard";
export {
  continueWithTemporaryWorkspace,
  useWorkspaceRecoveryState,
} from "./recovery/native_workspace_recovery";
export { flushWorkspaceRecovery } from "./recovery/recovery_storage";
export {
  hasOtherWorkspaceFileChanges,
  hasWorkspaceFileChanges,
  reloadBlocked,
  reserveMistyUpdate,
  setWorkspaceFileDirty,
  workspaceViewHasUnsavedChanges,
} from "./recovery/unsaved_changes";
export { useWorkspaceRecoveryRetry } from "./recovery/use_workspace_recovery_retry";
export { nativeWorkspaceRecoveryEnabled } from "./recovery/workspace_recovery_platform";

export {
  releaseWorkspaceViewRouteHistory,
  useWorkspaceViewFocused,
  useWorkspaceViewId,
  useWorkspaceViewShown,
} from "./tabs/WorkspaceViewRouteScope";
export { accountScopeFor, localAccountScope } from "./tabs/account_scope";
export {
  type DockSplitDirection,
  type WorkspaceDockNode,
  type WorkspaceLayout,
  type WorkspaceTab,
  type WorkspaceView,
} from "./tabs/workspace_views";
export { workspaceSurfaceFromRoute } from "./tabs/route_surface";
export {
  onSpaceWindowSwitch,
  spaceWindow,
  switchSpaceWindow,
  useSpaceWindowStore,
  type SpaceWindowIdentity,
} from "./tabs/space_window";
export { useWorkspaceStore } from "./tabs/use_workspace_store";
export { startWorkspaceSides } from "./tabs/workspace_sides";

export { LinkPreviewsRow } from "./settings/LinkPreviewsRow";
export { AccessibilitySection } from "./settings/AccessibilitySection";
export { AppearanceSection, WindowSection } from "./settings/AppearanceSection";
export {
  clearContentBackdrop,
  DEFAULT_CONTENT_BACKDROP_IDLE_PAUSE_SECONDS,
  hydrateContentBackdrop,
  setContentBackdropFile,
  setContentBackdropIdlePauseSeconds,
  setContentBackdropOpacity,
  triggerScreensaverPreview,
  useContentBackdrop,
} from "./settings/content_backdrop_store";

export {
  browserBlockingOverlayOpen,
  browserNoticeShown,
  collectTrackedOverlayElements,
  isOverlayRelevantNode,
} from "./page-runtime/browser_blocking_overlay";
export {
  hasBrowserWebviewSuspensions,
  isBrowserLayoutMoving,
  reconcileBrowserOverlayState,
  setBrowserPointerGestureActive,
  setBrowserWebviewsSuspended,
  useBrowserOverlay,
} from "./page-runtime/browser_overlay_runtime";
export {
  adoptedPages,
  browserRuntimeResumeEvent,
  desiredVisibleRuntimeIds,
  enqueue,
  hideRequest,
  keepLiveRuntimeIds,
  lastBounds,
  runtimeQueues,
  serializeBounds,
  setBrowserPagePresented,
  setBrowserRuntimeKeepLive,
  visibleRuntimeIds,
} from "./page-runtime/browser_runtime_sets";
export { useBrowserRuntimeStore } from "./page-runtime/browser_runtime_store";
export {
  cancelDeferredHide,
  completeHandoff,
  deferHideUntilHandoff,
  markBrowserPerf,
  onBrowserSettled,
} from "./page-runtime/browser_switch_handoff";
export { type BrowserBounds, type BrowserTheme } from "./page-runtime/page_runtime_types";

export { startProfileWindow } from "./profiles/profile_window";

export {
  spacesDirectory,
  spacesSnapshot,
  windowSpace,
  type SpaceSummary,
} from "./space-directory/space_directory";
export { MenuBarSection } from "./settings/MenuBarSection";
export { TrayVisibility } from "./TrayVisibility";
export { DesktopColors, DesktopColorEditor } from "./settings/DesktopColors";
