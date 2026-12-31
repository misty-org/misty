import { lazy, Suspense } from "react";
import type * as SettingsPageModule from "./SettingsPage";
import { preloadSettingsSections } from "./SettingsRegistry";
export * from "./components/DesktopSettingsUI";
export * from "./hooks/useDocumentAppAppearance";
export type { SettingsSection } from "./settingsTypes";
export { isSettingsSection } from "./settingsTypes";
export * from "./preferences/appTheme";
export { settingsBoolean } from "./preferences/preferences";
export { onSettingsApplied } from "./preferences/settingsSideEffects";
export * from "./preferences/useAppThemeStore";
export * from "./preferences/useSettingsStore";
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
export { SettingsPageScope } from "./device-preferences/SettingScope";
export { resolveSetting } from "./device-preferences/settingResolution";
export {
  openSettings,
  openSettingsEvent,
  useSettingsOpen,
  type OpenSettingsDetail,
} from "./openSettings";

export {
  DesktopSettingsNotice,
  DesktopSettingsRow,
  DesktopSettingsSection,
} from "./components/DesktopSettingsUI";
export { mutateState, readState as readDeviceState } from "./device-preferences/persistence";
export { applyCachedAppTheme } from "./preferences/appTheme";
export { useSettingsStore } from "./preferences/useSettingsStore";
export { SnapShotSection } from "./sections/SnapShotSection";
export { ChatSection } from "./sections/ChatSection";
export { DiffsSection } from "./sections/DiffsSection";
export { WorktreesSection } from "./sections/WorktreesSection";
export { getWorktreeDefaults, useWorktreeDefaults } from "./worktreeDefaults";
export { LaunchOnLoginRow, ReopenSessionRows } from "./sections/GeneralSection";
export { NotificationsSection } from "./sections/NotificationsSection";
export { BotControlsSection } from "./sections/BotControlsSection";
export { registerSettingsSections } from "./SettingsRegistry";
export type { SettingsContentProps } from "./settingsTypes";
export { searchSettings } from "./components/SettingsSearchResults";
export { SaveChangesBar } from "./components/SettingsSaveBar";
