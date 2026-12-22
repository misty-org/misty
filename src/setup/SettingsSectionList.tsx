import type { ComponentType } from "react";
import type { settingsSectionIds } from "./settings_sections";
import {
  AccountRemovalSection,
  AccountSection,
  ComputersSection,
  SessionsSection,
  ConnectedAgentsSection,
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
import { ArchivedThreadsSection, SourceControlSection, useSpacesStore } from "@/features/spaces";
import { DeviceHubSection } from "@/features/devices/hub";
import { MobilePairingSection } from "@/desktop/shell/DesktopLayout/MobilePairingSection";
import { ComputerUseSection } from "@/features/computer-use";
import { McpServersSection } from "@/features/engine-config/mcp";
import { NetworkSection } from "@/features/engine-config/network";
import { MaintenanceSection } from "@/desktop/shell/DesktopLayout/MaintenanceSection";
import { ProjectsSection } from "@/desktop/shell/DesktopLayout/ProjectsSection";
import {
  ConnectionsSection,
  AccessSection,
} from "@/desktop/shell/DesktopLayout/ConnectionsSection";
import { DiagnosticsSection } from "@/features/engine-config/performance";
import {
  DiffsSection,
  WorktreesSection,
  ChatSection,
  SnapShotSection,
  LabsSection,
  ThreadsSection,
  LaunchOnLoginRow,
  NotificationsSection,
  ReopenSessionRows,
  type SettingsContentProps,
} from "@/features/settings";
import { BrowserSection, WebsiteDataSection } from "@/features/browser";
import { ShortcutHintsRow, ShortcutsSection } from "@/features/shortcuts";
import { AboutSection, LicensesSection, UpdatesSection } from "@/features/updater";
import { VoiceAudioSection, VoiceVideoSection } from "@/features/voice";
import { MicrophoneTest, VoiceTranscriptionSection } from "@/features/voice/transcription";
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
    </>
  );
}

function AgentConnectionRows() {
  const spaces = useSpacesStore((state) => state.spaces);
  const available = useSpacesStore((state) => state.snapshotReady && !state.referenceOnly);
  return <ConnectedAgentsSection spaces={available ? spaces : []} />;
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
  about: AboutSection,
  "open-source-licenses": LicensesSection,
  server: ServerSection,
  network: NetworkSection,
  browser: BrowserSection,
  maintenance: MaintenanceSection,
  projects: ProjectsSection,
  connections: ConnectionsSection,
  access: () => (
    <AccessSection>
      <AgentConnectionRows />
    </AccessSection>
  ),
  diagnostics: DiagnosticsSection,
  notifications: NotificationsSection,
  appearance: AppearanceSection,
  display: DisplayRows,
  editor: EditorSection,
  "source-control": SourceControlSection,
  diffs: DiffsSection,
  worktrees: WorktreesSection,
  chat: ChatSection,
  "snap-shot": SnapShotSection,
  labs: LabsSection,
  threads: ThreadsSection,
  archived: ArchivedThreadsSection,
  "voice-audio": () => (
    <>
      <VoiceAudioSection />
      <MicrophoneTest />
    </>
  ),
  "voice-transcription": VoiceTranscriptionSection,
  "voice-video": VoiceVideoSection,
  shortcuts: ShortcutsSection,
  models: EngineSection,
  "device-hub": DeviceHubSection,
  "mobile-pairing": MobilePairingSection,
  "agents-computer-use": ComputerUseSection,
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
