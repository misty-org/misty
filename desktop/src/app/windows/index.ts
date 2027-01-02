export * from "./panes/dockSizes";
export * from "./panes/dockTree";
export * from "./panes/layoutTabs";
export * from "./tabs/workspaceViews";
export * from "./panes/paneNavigation";
export * from "./tabs/accountScope";
export * from "./profiles/profileWindow";
export * from "./tabs/spaceWindow";
export * from "./tabs/routeSurface";
export { enterSpaceOfRoute, spaceOfRoute } from "./tabs/routeSpace";
export * from "./tabs/pages";
export { useWindowDockingLayout } from "./panes/useWindowDockingLayout";
export * from "./tabs/useWorkspaceStore";
export { closedItemViews, type ClosedWorkspaceItem } from "./tabs/closedWorkspaceItems";
export { useFocusedPaneHistory } from "./panes/useFocusedPaneHistory";
export { paneHistoryEntries } from "./panes/paneHistory";
export { pressAsksForNewTab } from "./tabs/newTabPress";
export { useFocusedPageTravel, useReportPageTravel } from "./panes/pageTravel";
export * from "./tabs/useWorkspaceViewTitle";
export * from "./tabs/workspaceDefaultView";
export * from "./tabs/workspaceViewOperations";
export * from "./tabs/WorkspaceViewRouteScope";

export { StablePaneLayout } from "./panes/StablePaneLayout";
export { dockLeaves, dockTreeViews } from "./panes/dockTree";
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
} from "./panes/layoutTabs";
export { liftPanePresentation } from "./panes/paneDragPresentation";
export { panePlacement } from "./panes/panePlacement";
export { usePaneSwapMode, type PaneSwapDirection } from "./panes/paneSwapMode";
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
} from "./profiles/profileWindow";
export { UnsavedQuitGuard } from "./recovery/UnsavedQuitGuard";
export {
  continueWithTemporaryWorkspace,
  useWorkspaceRecoveryState,
} from "./recovery/nativeWorkspaceRecovery";
export { flushWorkspaceRecovery } from "./recovery/recoveryStorage";
export {
  hasOtherWorkspaceFileChanges,
  hasWorkspaceFileChanges,
  reloadBlocked,
  reserveMistyUpdate,
  setWorkspaceFileDirty,
  workspaceViewHasUnsavedChanges,
} from "./recovery/unsavedChanges";
export { useWorkspaceRecoveryRetry } from "./recovery/useWorkspaceRecoveryRetry";
export { nativeWorkspaceRecoveryEnabled } from "./recovery/workspaceRecoveryPlatform";

export {
  releaseWorkspaceViewRouteHistory,
  useWhileWorkspaceViewFocused,
  useWorkspaceViewFocused,
  useWorkspaceViewFocusWatch,
  useWorkspaceViewId,
  useWorkspaceViewShown,
  useWorkspaceViewShownWatch,
  type ViewWatch,
} from "./tabs/WorkspaceViewRouteScope";
export { accountScopeFor, localAccountScope } from "./tabs/accountScope";
export {
  type DockSplitDirection,
  type WorkspaceDockNode,
  type WorkspaceLayout,
  type WorkspaceTab,
  type WorkspaceView,
} from "./tabs/workspaceViews";
export { workspaceSurfaceFromRoute } from "./tabs/routeSurface";
export {
  onSpaceWindowSwitch,
  spaceWindow,
  switchSpaceWindow,
  useSpaceWindowStore,
  type SpaceWindowIdentity,
} from "./tabs/spaceWindow";
export { useWorkspaceStore } from "./tabs/useWorkspaceStore";
export { startWorkspaceSides } from "./tabs/workspaceSides";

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
} from "./settings/contentBackdropStore";

export {
  browserBlockingOverlayOpen,
  browserNoticeShown,
  collectTrackedOverlayElements,
  isOverlayRelevantNode,
} from "./page-runtime/browserBlockingOverlay";
export {
  pageTookKeyboard,
  returnKeyboardToPage,
  watchBrowserKeyboard,
} from "./page-runtime/browserKeyboard";
export {
  hasBrowserWebviewSuspensions,
  isBrowserLayoutMoving,
  reconcileBrowserOverlayState,
  setBrowserPointerGestureActive,
  setBrowserWebviewsSuspended,
} from "./page-runtime/browserOverlayRuntime";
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
} from "./page-runtime/browserRuntimeSets";
export { useBrowserRuntimeStore } from "./page-runtime/browserRuntimeStore";
export {
  cancelDeferredHide,
  completeHandoff,
  deferHideUntilHandoff,
  markBrowserPerf,
  onBrowserSettled,
} from "./page-runtime/browserSwitchHandoff";
export { type BrowserBounds, type BrowserTheme } from "./page-runtime/pageRuntimeTypes";

export { startProfileWindow } from "./profiles/profileWindow";

export {
  spacesDirectory,
  spacesSnapshot,
  windowSpace,
  type SpaceSummary,
} from "./space-directory/spaceDirectory";
export { MenuBarSection } from "./settings/MenuBarSection";
export { TrayVisibility } from "./TrayVisibility";
export { DesktopColors, DesktopColorEditor } from "./settings/DesktopColors";
