import { useCallback, useEffect, useState } from "react";
import { Button, ErrorState, notify, PaneLoading, useConfirmDelete } from "@misty-ui/desktop";
import { disk, type BackupSettings } from "@/features/file-access";
import { DesktopSettingsRow as SettingsRow, type SettingsContentProps } from "@/features/settings";
import { DropdownControl, SwitchControl } from "@/features/settings/SettingsControls";
import { createDeviceSetting } from "@/shared/lib/deviceSetting";
import { pickPaths } from "@/shared/lib/filePick";
import { formatDate, messageOf } from "@/features/file-manager/format";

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
      description="Misty keeps what an agent replaces, and earlier versions in places set to keep them. The oldest go first once they pass this."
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
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const { confirm, dialog } = useConfirmDelete();

  const read = useCallback(() => {
    setError("");
    void disk
      .backupSettings()
      .then(setSettings, (cause) => setError(messageOf(cause, "Misty couldn't read them.")));
  }, []);
  useEffect(read, [read]);

  if (error)
    return (
      <ErrorState
        inline
        title="The backup settings couldn't be read"
        line={error}
        action={{ label: "Try again", variant: "secondary", onClick: read }}
      />
    );
  if (!settings) return <PaneLoading label="Back up to" inline />;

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
