import type { ComponentType } from "react";
import type { settingsSectionIds } from "./settings_sections";
import {
  AccountRemovalSection,
  AccountSection,
  ServerSection,
  ComputersSection,
  TwoFactorSection,
} from "@/features/account";
import { BlockedSection, StatusSection } from "@/features/direct";
import {
  AgentDeleteSection,
  AgentFoldersSection,
  AgentGrantsSection,
  AgentPermissionsSection,
  EngineSection,
  KeepAwakeSection,
  FoldersSection,
  VersionsSection,
  SandboxPermissionsSection,
} from "@/features/agents";
import {
  AccessibilitySection,
  AppearanceSection,
  LinkPreviewsRow,
  MenuBarSection,
  WindowSection,
} from "@/features/app-windows";
import { NetworkSection } from "@/features/engine-config/network";
import { DiagnosticsSection } from "@/features/engine-config/performance";
import {
  LaunchOnLoginRow,
  NotificationsSection,
  ReopenSessionRows,
  type SettingsContentProps,
} from "@/features/settings";
import { AppsSettingsSection } from "@/features/spaces/apps";
import { ShortcutHintsRow, ShortcutsSection } from "@/features/shortcuts";
import { UpdatesSection } from "@/features/updater";
import { ComputerUseSection } from "@/features/computer-use";
import { agentsSettingsSections } from "./AgentsSettingsSections";

function StartupRows(props: SettingsContentProps) {
  return (
    <>
      <LaunchOnLoginRow {...props} />
      <MenuBarSection {...props} />
      <ReopenSessionRows {...props} />
    </>
  );
}

function DisplayRows(props: SettingsContentProps) {
  return (
    <>
      <WindowSection {...props} />
      <AccessibilitySection {...props} />
      <LinkPreviewsRow {...props} />
      <ShortcutHintsRow {...props} />
    </>
  );
}

function FolderRows() {
  return <AgentFoldersSection />;
}

function PermissionRows() {
  return (
    <>
      <SandboxPermissionsSection />
      <AgentDeleteSection />
      <ComputerUseSection />
    </>
  );
}

export const settingsSections = {
  account: AccountSection,
  status: StatusSection,
  computers: ComputersSection,
  "two-factor": TwoFactorSection,
  blocked: BlockedSection,
  "account-removal": AccountRemovalSection,
  general: StartupRows,
  updates: UpdatesSection,
  server: ServerSection,
  network: NetworkSection,
  diagnostics: DiagnosticsSection,
  notifications: NotificationsSection,
  appearance: AppearanceSection,
  display: DisplayRows,
  shortcuts: ShortcutsSection,
  "apps-data": AppsSettingsSection,
  models: EngineSection,
  "agents-permissions": AgentPermissionsSection,
  "agents-approvals": AgentGrantsSection,
  "agents-folders": FolderRows,
  "agents-lending": FoldersSection,
  "agents-versions": VersionsSection,
  "agents-sandbox": PermissionRows,
  "agents-screens": KeepAwakeSection,
  ...agentsSettingsSections,
} satisfies Record<(typeof settingsSectionIds)[number], ComponentType<SettingsContentProps>>;
