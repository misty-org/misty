import type { ComponentType } from "react";
import type { settingsSectionIds } from "./settings_sections";
import {
  AccountRemovalSection,
  AccountSection,
  SessionsSection,
  PasswordSection,
  TwoFactorSection,
} from "@/features/account";
import { BlockedSection, StatusSection } from "@/features/presence";
import {
  AgentBehaviorSection,
  AgentFoldersSection,
  AgentGrantsSection,
  AgentPermissionsSection,
  FoldersSection,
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
import { MaintenanceSection } from "@/desktop/shell/DesktopLayout/MaintenanceSection";
import { ProjectsSection } from "@/desktop/shell/DesktopLayout/ProjectsSection";
import { DiagnosticsSection } from "@/features/engine-config/performance";
import {
  DesktopSettingsRow,
  DiffsSection,
  WorktreesSection,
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
  return <SandboxPermissionsSection />;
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
  projects: ProjectsSection,
  diagnostics: DiagnosticsSection,
  notifications: NotificationsSection,
  appearance: AppearanceSection,
  display: DisplayRows,
  "source-control": SourceControlSection,
  diffs: DiffsSection,
  worktrees: WorktreesSection,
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
  "agents-behavior": AgentBehaviorSection,
  "agents-permissions": AgentPermissionsSection,
  "agents-approvals": AgentGrantsSection,
  "agents-folders": FolderRows,
  "agents-lending": FoldersSection,
  "agents-sandbox": PermissionRows,
} satisfies Record<(typeof settingsSectionIds)[number], ComponentType<SettingsContentProps>>;
