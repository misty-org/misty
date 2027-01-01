import { MistyCommandRow } from "@features/build/list/MistyCommandRow";
import type { ComponentType } from "react";
import type { settingsSectionIds } from "./settingsSections";
import {
  AlertKindsSection,
  AccountRemovalSection,
  AccountSection,
  SessionsSection,
  PasswordSection,
  TwoFactorSection,
} from "@features/account";
import { AutoPolicySection } from "@features/spaces/permissions";
import { BlockedSection, StatusSection } from "@features/spaces/presence";
import {
  AgentFoldersSection,
  AgentGrantsSection,
  AgentPermissionsSection,
  FoldersSection,
  KeepAwakeSection,
  SandboxPermissionsSection,
} from "@features/agents";
import {
  AccessibilitySection,
  AppearanceSection,
  LinkPreviewsRow,
  MenuBarSection,
  WindowSection,
} from "@app/windows";
import { SourceControlSection } from "@features/spaces";
import {
  ConnectedStorageSection,
  FilesAccessSection,
  FilesBackupsSection,
  FilesDropboxSection,
  FilesOneDriveSection,
  FilesS3Section,
  FilesSftpSection,
  FilesVersionsSection,
  FilesWebDavSection,
} from "@features/files";
import { BuddySection } from "@features/agents/buddy/BuddySection";
import { NetworkSection } from "@features/agents/engine-config/network";
import { MaintenanceSection } from "@features/settings/shell/MaintenanceSection";
import { WorktreesSettingsPage } from "@features/build/WorktreeSettingsPage";
import { ModelRoutingSection } from "@features/agents/routing";
import { ModelSelectionGuideSection } from "@features/settings/settingsSections";
import { ShellSettingsSection } from "@features/settings/settingsSections";
import { DiagnosticsSection } from "@features/agents/engine-config/performance";
import {
  DesktopSettingsSection,
  DiffsSection,
  ChatSection,
  SnapShotSection,
  LaunchOnLoginRow,
  NotificationsSection,
  ReopenSessionRows,
  type SettingsContentProps,
} from "@features/settings";
import { BrowserSection, WebsiteDataSection } from "@features/browser";
import { ShortcutHintsRow, ShortcutsSection } from "@features/settings/shortcuts";
import { AboutSection, LicensesSection, UpdatesSection } from "@features/account/updater";
import { VoiceAudioSection, VoiceVideoSection } from "@features/spaces/voice";
import { MicrophoneTest, VoiceTranscriptionSection } from "@features/spaces/voice/transcription";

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
  "files-google-drive": ConnectedStorageSection,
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
