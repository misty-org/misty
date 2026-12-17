import { lazy, Suspense } from "react";
import type * as SettingsPageModule from "./SettingsPage";
import { preloadSettingsSections } from "./SettingsRegistry";
export * from "./components/DesktopSettingsUI";
export * from "./hooks/use_document_app_appearance";
export type { SettingsSection } from "./settings_types";
export { isSettingsSection } from "./settings_types";
export type { DesktopSettingsNavEntry } from "./components/SettingsNavigation";
export * from "./preferences/app_theme";
export { settingsBoolean } from "./preferences/preferences";
export { onSettingsApplied } from "./preferences/settings_side_effects";
export * from "./preferences/use_app_theme_store";
export * from "./preferences/use_settings_store";
const loadSettingsPage = () => import("./SettingsPage");
export function preloadSettingsWorkspace(): Promise<typeof SettingsPageModule> {
  return Promise.all([loadSettingsPage(), preloadSettingsSections()]).then(([page]) => page);
}
const Workspace = lazy(async () => ({ default: (await loadSettingsPage()).SettingsWorkspace }));
type SettingsWorkspaceProps = {
  presentation?: "page" | "overlay";
  onClose?: () => void;
};
export function SettingsWorkspace(props: SettingsWorkspaceProps) {
  return (
    <Suspense fallback={null}>
      <Workspace {...props} />
    </Suspense>
  );
}
export { blockIfUnsaved, useDevicePreferences } from "./device-preferences/store";
export { resolveSetting } from "./device-preferences/setting_resolution";
export {
  openSettings,
  openSettingsEvent,
  useSettingsOpen,
  type OpenSettingsDetail,
} from "./open_settings";

export {
  DesktopSettingsNotice,
  DesktopSettingsRow,
  DesktopSettingsSection,
} from "./components/DesktopSettingsUI";
export { mutateState, readState as readDeviceState } from "./device-preferences/persistence";
export { applyCachedAppTheme } from "./preferences/app_theme";
export { useSettingsStore } from "./preferences/use_settings_store";
export { LabsSection } from "./sections/LabsSection";
export { SnapShotSection } from "./sections/SnapShotSection";
export { ChatSection } from "./sections/ChatSection";
export { ThreadsSection } from "./sections/ThreadsSection";
export { DiffsSection } from "./sections/DiffsSection";
export { WorktreesSection } from "./sections/WorktreesSection";
export { useWorktreeDefaults } from "./worktree_defaults";
export { useDiffDisplay } from "./diff_display";
export { LaunchOnLoginRow, ReopenSessionRows } from "./sections/GeneralSection";
export { NotificationsSection } from "./sections/NotificationsSection";
export { preloadSettingsSections, registerSettingsSections } from "./SettingsRegistry";
export type { SettingsContentProps } from "./settings_types";
export { searchSettings } from "./components/SettingsSearchResults";
export { SaveChangesBar } from "./components/SettingsSaveBar";
export { installMobilePushSync } from "./mobile_push";
