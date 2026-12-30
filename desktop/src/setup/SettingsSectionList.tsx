import { MistyCommandRow } from "@/desktop/shell/DesktopLayout/build-page/list/MistyCommandRow";
import type { ComponentType } from "react";
import type { settingsSectionIds } from "./settings_sections";
import {
  AlertKindsSection,
  AccountRemovalSection,
  AccountSection,
  SessionsSection,
  PasswordSection,
  TwoFactorSection,
} from "@/features/account";
import { AutoPolicySection } from "@/features/permissions";
import { BlockedSection, StatusSection } from "@/features/presence";
import {
  AgentFoldersSection,
  AgentGrantsSection,
  AgentPermissionsSection,
  FoldersSection,
  KeepAwakeSection,
  SandboxPermissionsSection,
} from "@/features/agents";
import {
  AccessibilitySection,
  AppearanceSection,
  LinkPreviewsRow,
  MenuBarSection,
  WindowSection,
} from "@/features/app-windows";
import { SourceControlSection } from "@/features/spaces";
import {
  FilesAccessSection,
  FilesBackupsSection,
  FilesDropboxSection,
  FilesGoogleDriveSection,
  FilesOneDriveSection,
  FilesS3Section,
  FilesSftpSection,
  FilesVersionsSection,
  FilesWebDavSection,
} from "@/features/file-manager";
import { BuddySection } from "@/features/buddy/BuddySection";
import { NetworkSection } from "@/features/engine-config/network";
import { MaintenanceSection } from "@/desktop/shell/DesktopLayout/settings/MaintenanceSection";
import { WorktreesSettingsPage } from "@/desktop/shell/DesktopLayout/build-page/WorktreeSettingsPage";
import { ModelRoutingSection } from "@/features/agents/routing";
import { ModelSelectionGuideSection } from "@/features/settings/settings_sections";
import { ShellSettingsSection } from "@/features/settings/settings_sections";
import { DiagnosticsSection } from "@/features/engine-config/performance";
import {
  DesktopSettingsSection,
  DiffsSection,
  ChatSection,
  SnapShotSection,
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

function StartupRows(props: SettingsContentProps) {
  return (
    <>
      <LaunchOnLoginRow {...props} />
      <MenuBarSection {...props} />
      <ReopenSessionRows {...props} />
      <ShellSettingsSection />
      <MistyCommandRow />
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
      <AutoPolicySection />
      <DesktopSettingsSection title="Permissions">
        <SandboxPermissionsSection />
      </DesktopSettingsSection>
    </>
  );
}

export const settingsSections = {
  account: AccountSection,
  status: StatusSection,
  "account-removal": AccountRemovalSection,
  sessions: () => <SessionsSection filterByDevice />,
  "two-factor": TwoFactorSection,
  password: PasswordSection,
  blocked: BlockedSection,
  "website-data": WebsiteDataSection,
  general: StartupRows,
  updates: UpdatesSection,
  about: AboutSection,
  "open-source-licenses": LicensesSection,
  network: NetworkSection,
  browser: BrowserSection,
  maintenance: MaintenanceSection,
  diagnostics: DiagnosticsSection,
  notifications: () => <NotificationsSection alertKinds={<AlertKindsSection />} />,
  appearance: AppearanceSection,
  display: DisplayRows,
  "source-control": SourceControlSection,
  diffs: DiffsSection,
  worktrees: WorktreesSettingsPage,
  "files-access": FilesAccessSection,
  "files-google-drive": FilesGoogleDriveSection,
  "files-onedrive": FilesOneDriveSection,
  "files-dropbox": FilesDropboxSection,
  "files-s3": FilesS3Section,
  "files-webdav": FilesWebDavSection,
  "files-sftp": FilesSftpSection,
  "files-versions": FilesVersionsSection,
  "files-backups": FilesBackupsSection,
  chat: ChatSection,
  "snap-shot": SnapShotSection,
  "voice-audio": () => (
    <>
      <VoiceAudioSection />
      <MicrophoneTest />
    </>
  ),
  "voice-transcription": VoiceTranscriptionSection,
  "voice-video": VoiceVideoSection,
  shortcuts: ShortcutsSection,
  "agents-buddy": BuddySection,
  "agents-behavior": () => (
    <>
      <DesktopSettingsSection title="Behavior">
        <KeepAwakeSection />
      </DesktopSettingsSection>
      <ModelRoutingSection />
      <ModelSelectionGuideSection />
    </>
  ),
  "agents-permissions": AgentPermissionsSection,
  "agents-approvals": AgentGrantsSection,
  "agents-folders": FolderRows,
  "agents-lending": FoldersSection,
  "agents-sandbox": PermissionRows,
} satisfies Record<(typeof settingsSectionIds)[number], ComponentType<SettingsContentProps>>;
