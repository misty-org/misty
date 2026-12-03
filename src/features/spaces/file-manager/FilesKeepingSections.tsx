import { useEffect, useState } from "react";
import { Button, notify, useConfirmDelete } from "@misty/ui";
import { disk, type BackupSettings, type CloudClients } from "@/features/files";
import {
  DesktopSettingsRow as SettingsRow,
  DesktopSettingsRowSkeleton,
  type SettingsContentProps,
} from "@/features/settings";
import { DropdownControl, SwitchControl, TextControl } from "@/features/settings/SettingsControls";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import { pickPaths } from "@/shared/lib/file_pick";
import { formatDate, messageOf } from "./format";

const GB = 1024 * 1024 * 1024;
const versionChoices = [
  { value: "1", label: "1 GB" },
  { value: "5", label: "5 GB" },
  { value: "10", label: "10 GB" },
  { value: "25", label: "25 GB" },
  { value: "none", label: "No limit" },
];

const useSavedVersionsChoice = createDeviceSetting<string>({
  scope: "files-versions-choice",
  defaults: "10",
  normalize: (stored) =>
    typeof stored === "string" && versionChoices.some((item) => item.value === stored)
      ? stored
      : "10",
});

export function FilesVersionsSection(props: SettingsContentProps) {
  const chosen = useSavedVersionsChoice((state) => state.value);
  return (
    <SettingsRow
      label="Keep earlier versions up to"
      description="The oldest go first once versions of files on this computer pass this."
    >
      <DropdownControl
        value={chosen}
        options={versionChoices}
        disabled={props.working}
        onValueChange={(value) => {
          const bytes = value === "none" ? null : Number(value) * GB;
          disk
            .setVersionsLimit(bytes)
            .then(() => useSavedVersionsChoice.getState().set(value))
            .catch(() =>
              notify({ message: "The size couldn't be changed. Try again.", tone: "error" }),
            );
        }}
      />
    </SettingsRow>
  );
}

const nameOfFolder = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

export function FilesBackupsSection(props: SettingsContentProps) {
  const [settings, setSettings] = useState<BackupSettings | null>(null);
  const [busy, setBusy] = useState(false);
  const { confirm, dialog } = useConfirmDelete();

  useEffect(() => {
    void disk
      .backupSettings()
      .then(setSettings, () =>
        setSettings({ folder: null, daily: false, versions: false, lastAt: null }),
      );
  }, []);

  if (!settings)
    return <DesktopSettingsRowSkeleton label="Back up to" description control="button" />;

  const save = (next: BackupSettings) =>
    disk
      .setBackupSettings(next)
      .then(setSettings, (cause) =>
        notify({ message: messageOf(cause, "That couldn't be changed."), tone: "error" }),
      );

  const chooseFolder = async () => {
    const [folder] = await pickPaths({ folders: true, title: "Choose where backups go" });
    if (folder) await save({ ...settings, folder });
  };

  const backUpNow = async () => {
    setBusy(true);
    try {
      await disk.backUpNow();
      setSettings(await disk.backupSettings());
      notify({ message: "Misty's data is backed up." });
    } catch (cause) {
      notify({ message: messageOf(cause, "The backup couldn't be made."), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  const restore = async () => {
    const [backup] = await pickPaths({ title: "Choose a backup", accept: [".zip"] });
    if (!backup) return;
    await confirm({
      title: "Restore from this backup?",
      what:
        "Misty's places, albums, versions and settings here are replaced by the backup's " +
        "the next time Misty starts. Your files stay as they are.",
      confirmLabel: "Restore",
      onConfirm: async () => {
        await disk.restoreBackup(backup);
        notify({ message: "The backup is put back when Misty starts again." });
      },
    });
  };

  return (
    <>
      <SettingsRow
        label="Back up to"
        description={
          settings.lastAt
            ? `Last backed up ${formatDate(settings.lastAt)}.`
            : "Misty's own data: places, albums, versions and settings. Never your files or sign-ins."
        }
      >
        <Button disabled={props.working || busy} onClick={() => void chooseFolder()}>
          {settings.folder ? nameOfFolder(settings.folder) : "Choose folder"}
        </Button>
      </SettingsRow>
      <SettingsRow label="Back up every day">
        <SwitchControl
          checked={settings.daily}
          disabled={props.working || !settings.folder}
          onChange={(daily) => void save({ ...settings, daily })}
        />
      </SettingsRow>
      <SettingsRow label="Include earlier versions" description="Versions can take a lot of room.">
        <SwitchControl
          checked={settings.versions}
          disabled={props.working}
          onChange={(versions) => void save({ ...settings, versions })}
        />
      </SettingsRow>
      <SettingsRow label="Back up now">
        <Button
          disabled={props.working || busy || !settings.folder}
          onClick={() => void backUpNow()}
        >
          Back up
        </Button>
      </SettingsRow>
      <SettingsRow label="Restore from a backup">
        <Button disabled={props.working || busy} onClick={() => void restore()}>
          Restore
        </Button>
      </SettingsRow>
      {dialog}
    </>
  );
}

const providerRows: {
  key: keyof CloudClients;
  label: string;
  description?: string;
}[] = [
  {
    key: "gdriveClientId",
    label: "Google Drive client ID",
    description: "From a Google OAuth client of the Desktop app type.",
  },
  { key: "gdriveClientSecret", label: "Google Drive client secret" },
  {
    key: "onedriveClientId",
    label: "OneDrive client ID",
    description: "From an Azure public client with http://localhost as its redirect.",
  },
  {
    key: "dropboxClientId",
    label: "Dropbox client ID",
    description: "From a Dropbox app whose redirect is http://127.0.0.1:53682/callback.",
  },
];

export function FilesProvidersSection(props: SettingsContentProps) {
  const [clients, setClients] = useState<CloudClients | null>(null);

  useEffect(() => {
    void disk.cloudClients().then(setClients, () =>
      setClients({
        gdriveClientId: "",
        gdriveClientSecret: "",
        onedriveClientId: "",
        dropboxClientId: "",
      }),
    );
  }, []);

  if (!clients)
    return (
      <DesktopSettingsRowSkeleton
        label="Google Drive client ID"
        rows={providerRows.length}
        control="button"
      />
    );

  const save = (next: CloudClients) =>
    disk
      .setCloudClients(next)
      .then(setClients, (cause) =>
        notify({ message: messageOf(cause, "That couldn't be saved."), tone: "error" }),
      );

  return (
    <>
      {providerRows.map((row) => (
        <SettingsRow key={row.key} label={row.label} description={row.description}>
          <TextControl
            value={clients[row.key]}
            disabled={props.working}
            onCommit={(value) => void save({ ...clients, [row.key]: value })}
          />
        </SettingsRow>
      ))}
    </>
  );
}
