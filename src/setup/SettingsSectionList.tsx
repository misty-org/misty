import type { ComponentType } from "react";
import type { settingsSectionIds } from "./settings_sections";
import {
  AccountRemovalSection,
  AccountSection,
  ComputersSection,
  SessionsSection,
  PasswordSection,
  ServerSection,
  TwoFactorSection,
} from "@/features/account";
import { BlockedSection, StatusSection } from "@/features/presence";
import {
  AgentBehaviorSection,
  AgentDeleteSection,
  AgentFoldersSection,
  AgentGrantsSection,
  AgentPermissionsSection,
  EditorSection,
  ConnectedAppsSection,
  EngineSection,
  FoldersSection,
  SandboxPermissionsSection,
  VersionsSection,
} from "@/features/agents";
import {
  AccessibilitySection,
  AppearanceSection,
  LinkPreviewsRow,
  MenuBarSection,
  WindowSection,
} from "@/features/app-windows";
import { ComputerUseSection } from "@/features/computer-use";
import { McpServersSection } from "@/features/engine-config/mcp";
import { NetworkSection } from "@/features/engine-config/network";
import { DiagnosticsSection } from "@/features/engine-config/performance";
import {
  LaunchOnLoginRow,
  NotificationsSection,
  ReopenSessionRows,
  type SettingsContentProps,
} from "@/features/settings";
import { WebsiteDataSection } from "@/features/browser";
import { ShortcutHintsRow, ShortcutsSection } from "@/features/shortcuts";
import { UpdatesSection } from "@/features/updater";
import { VoiceAudioSection, VoiceVideoSection } from "@/features/voice";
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
  "account-removal": AccountRemovalSection,
  sessions: () => (
    <>
      <ComputersSection />
      <SessionsSection />
    </>
  ),
  "two-factor": TwoFactorSection,
  password: PasswordSection,
  blocked: BlockedSection,
  "website-data": WebsiteDataSection,
  general: StartupRows,
  updates: UpdatesSection,
  server: ServerSection,
  network: NetworkSection,
  diagnostics: DiagnosticsSection,
  notifications: NotificationsSection,
  appearance: AppearanceSection,
  display: DisplayRows,
  editor: EditorSection,
  "voice-audio": VoiceAudioSection,
  "voice-video": VoiceVideoSection,
  shortcuts: ShortcutsSection,
  models: EngineSection,
  "agents-behavior": AgentBehaviorSection,
  "agents-permissions": AgentPermissionsSection,
  "agents-approvals": AgentGrantsSection,
  "agents-folders": FolderRows,
  "agents-lending": FoldersSection,
  "agents-versions": VersionsSection,
  "agents-sandbox": PermissionRows,
  "connected-apps": ConnectedAppsSection,
  "mcp-servers": McpServersSection,
  ...agentsSettingsSections,
} satisfies Record<(typeof settingsSectionIds)[number], ComponentType<SettingsContentProps>>;
