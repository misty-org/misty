import { LogIn, Pencil, Plus, RefreshCw, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  Button,
  ErrorState,
  MenuItem,
  notify,
  PaneLoading,
  SecretField,
  StateMark,
  useConfirmDelete,
} from "@misty-ui/desktop";
import {
  disk,
  onFilesEvent,
  sourcesAPI,
  sourcesEvent,
  type CloudClients,
  type CloudClientsChange,
  type Source,
} from "@/features/file-access";
import {
  DesktopSettingsRow as SettingsRow,
  useSettingsSectionAction,
  type SettingsContentProps,
} from "@/features/settings";
import { TextControl } from "@/features/settings/SettingsControls";
import { AddLocationDialog } from "@/features/file-manager/dialogs/AddLocationDialog";
import { messageOf } from "@/features/file-manager/format";
import { leftOutLine, useLeftOut, useLoadLeftOut } from "@/features/file-manager/views/leftOut";
import { useFailedSignIn } from "./signIns";
import {
  isStorage,
  removalOf,
  serviceNamed,
  type AddedStorage,
  type StorageService,
} from "./storageServices";

type Accounts =
  | { status: "loading" }
  | { status: "failed"; message: string }
  | { status: "ready"; sources: AddedStorage[] };

function useAccounts(service: StorageService) {
  const [accounts, setAccounts] = useState<Accounts>({ status: "loading" });
  const load = useCallback(
    () =>
      void sourcesAPI.places().then(
        ({ sources }) =>
          setAccounts({
            status: "ready",
            sources: sources.filter(isStorage).filter(({ origin }) => origin.service === service),
          }),
        (cause) =>
          setAccounts({
            status: "failed",
            message: messageOf(cause, "Your accounts couldn't be listed."),
          }),
      ),
    [service],
  );
  useEffect(() => {
    load();
    return onFilesEvent(sourcesEvent, load);
  }, [load]);
  return { accounts, load };
}

function lineOf(source: Source): string | undefined {
  if (source.origin.type !== "cloud") return undefined;
  const { account, root } = source.origin;
  const where = [account, root].filter(Boolean).join(", ");
  if (source.availability === "live") return where || undefined;
  return where ? `Offline, ${where}` : "Offline";
}

function AccountRow({
  source,
  verb,
  working,
  onChange,
  onRemove,
}: {
  source: Source;
  verb: string;
  working: boolean;
  /** Not for a drive, whose account is the one that was signed in to. */
  onChange?(): void;
  onRemove(): void;
}) {
  const [looking, setLooking] = useState(false);
  const missing = leftOutLine(useLeftOut(source));
  const lookAgain = async () => {
    setLooking(true);
    try {
      await sourcesAPI.rescan(source.id);
    } catch (cause) {
      notify({ message: messageOf(cause, "It couldn't be looked at again."), tone: "error" });
    } finally {
      setLooking(false);
    }
  };
  return (
    <SettingsRow
      label={source.name}
      description={[lineOf(source), missing].filter(Boolean).join(". ") || undefined}
    >
      <div className="flex gap-2">
        {missing ? (
          <Button disabled={working || looking} onClick={() => void lookAgain()}>
            Look again
          </Button>
        ) : null}
        {onChange ? (
          <Button disabled={working} onClick={onChange}>
            Change
          </Button>
        ) : null}
        <Button disabled={working} onClick={onRemove}>
          {verb}
        </Button>
      </div>
    </SettingsRow>
  );
}

function AccountRows({
  service,
  working,
  ready = true,
}: {
  service: StorageService;
  working: boolean;
  /** The client details its sign-in needs are saved. */
  ready?: boolean;
}) {
  const { title, signIn } = serviceNamed(service);
  const { accounts, load } = useAccounts(service);
  const [adding, setAdding] = useState(false);
  const [changing, setChanging] = useState<AddedStorage | null>(null);
  const failed = useFailedSignIn("settings", service);
  useLoadLeftOut();
  const { confirm, dialog } = useConfirmDelete();
  const verb = signIn ? "Sign out" : "Remove";
  useSettingsSectionAction({
    label: signIn ? "Sign in" : "Add",
    icon: signIn ? LogIn : Plus,
    showLabel: true,
    disabled: working || !ready,
    onSelect: () => setAdding(true),
  });

  const remove = (source: Source) =>
    void confirm({
      ...removalOf(source),
      onConfirm: async () => {
        await sourcesAPI.remove(source.id);
        load();
      },
    });

  return (
    <>
      {accounts.status === "loading" ? (
        <PaneLoading label={`${title} accounts`} inline />
      ) : accounts.status === "failed" ? (
        <ErrorState
          inline
          title="Your accounts couldn't be listed"
          line={accounts.message}
          action={{ label: "Try again", variant: "secondary", onClick: load }}
        />
      ) : accounts.sources.length ? (
        accounts.sources.map((source) => (
          <AccountRow
            key={source.id}
            source={source}
            verb={verb}
            working={working}
            onChange={signIn ? undefined : () => setChanging(source)}
            onRemove={() => remove(source)}
          />
        ))
      ) : (
        <SettingsRow label={signIn ? "Not signed in" : "Nothing added yet"}>{null}</SettingsRow>
      )}
      {failed ? (
        <ErrorState
          inline
          title={`Signing in to ${title} didn't finish`}
          line={failed.error}
          action={{
            label: "Try again",
            variant: "secondary",
            disabled: working || !ready,
            onClick: () => setAdding(true),
          }}
        />
      ) : null}
      {adding ? (
        <AddLocationDialog
          service={service}
          failed={failed ?? undefined}
          onClose={() => setAdding(false)}
        />
      ) : null}
      {changing ? (
        <AddLocationDialog
          service={service}
          change={changing}
          onClose={() => {
            setChanging(null);
            load();
          }}
        />
      ) : null}
      {dialog}
    </>
  );
}

type ClientId = "gdriveClientId" | "onedriveClientId" | "dropboxClientId";

function VendorSection({
  service,
  idKey,
  idLabel,
  how,
  secret = false,
  working,
}: {
  service: StorageService;
  idKey: ClientId;
  idLabel: string;
  how: string;
  secret?: boolean;
  working: boolean;
}) {
  const [clients, setClients] = useState<CloudClients | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(() => {
    setError(null);
    void disk
      .cloudClients()
      .then(setClients, (cause) =>
        setError(messageOf(cause, "Your client details couldn't be read.")),
      );
  }, []);
  useEffect(load, [load]);

  const save = async (change: CloudClientsChange) => setClients(await disk.setCloudClients(change));

  return (
    <>
      <AccountRows service={service} working={working} ready={Boolean(clients?.[idKey])} />
      {error ? (
        <ErrorState
          inline
          title="Your client details couldn't be read"
          line={error}
          action={{ label: "Try again", variant: "secondary", onClick: load }}
        />
      ) : clients === null ? (
        <PaneLoading label="Client details" inline />
      ) : (
        <>
          <SettingsRow label={idLabel} description={how}>
            <TextControl
              value={clients[idKey]}
              disabled={working}
              onCommit={(value) =>
                void save({ [idKey]: value.trim() }).catch((cause: unknown) =>
                  notify({ message: messageOf(cause, "That couldn't be saved."), tone: "error" }),
                )
              }
            />
          </SettingsRow>
          {secret ? (
            <SettingsRow label="Client secret" description="From the same OAuth client.">
              <SecretField
                label="Google client secret"
                className="w-60 max-w-full"
                placeholder="Paste the secret"
                saved={clients.gdriveSecretSaved}
                disabled={working}
                onSave={(value) => save({ gdriveClientSecret: value })}
                onRemove={() => save({ gdriveClientSecret: "" })}
              />
            </SettingsRow>
          ) : null}
        </>
      )}
    </>
  );
}

export const FilesGoogleDriveSection = ({ working }: SettingsContentProps) => (
  <VendorSection
    service="gdrive"
    idKey="gdriveClientId"
    idLabel="Client ID"
    how="In Google Cloud Console, turn on the Google Drive API and create an OAuth client of the Desktop app type."
    secret
    working={working}
  />
);

export const FilesOneDriveSection = ({ working }: SettingsContentProps) => (
  <VendorSection
    service="onedrive"
    idKey="onedriveClientId"
    idLabel="Application ID"
    how="In the Microsoft Entra admin center, register an app with the mobile and desktop redirect http://localhost/callback."
    working={working}
  />
);

export const FilesDropboxSection = ({ working }: SettingsContentProps) => (
  <VendorSection
    service="dropbox"
    idKey="dropboxClientId"
    idLabel="App key"
    how="In the Dropbox App Console, create an app that can read and write files, with the redirect http://127.0.0.1:53682/callback."
    working={working}
  />
);

export const FilesS3Section = ({ working }: SettingsContentProps) => (
  <AccountRows service="s3" working={working} />
);

export const FilesWebDavSection = ({ working }: SettingsContentProps) => (
  <AccountRows service="webdav" working={working} />
);

export const FilesSftpSection = ({ working }: SettingsContentProps) => (
  <AccountRows service="sftp" working={working} />
);

/** One unified row group for all connected cloud drives and remote storage accounts. */
export function ConnectedStorageSection({ working }: SettingsContentProps) {
  const [accounts, setAccounts] = useState<Accounts>({ status: "loading" });
  const [adding, setAdding] = useState(false);
  const [changing, setChanging] = useState<AddedStorage | null>(null);
  const [lookingId, setLookingId] = useState<string | null>(null);
  useLoadLeftOut();
  const { confirm, dialog } = useConfirmDelete();

  const load = useCallback(
    () =>
      void sourcesAPI.places().then(
        ({ sources }) =>
          setAccounts({
            status: "ready",
            sources: sources.filter(isStorage),
          }),
        (cause) =>
          setAccounts({
            status: "failed",
            message: messageOf(cause, "Your connected storage couldn't be listed."),
          }),
      ),
    [],
  );

  useEffect(() => {
    load();
    return onFilesEvent(sourcesEvent, load);
  }, [load]);

  useSettingsSectionAction({
    label: "Add storage",
    icon: Plus,
    showLabel: true,
    disabled: working,
    onSelect: () => setAdding(true),
  });

  const remove = (source: AddedStorage) =>
    void confirm({
      ...removalOf(source),
      onConfirm: async () => {
        await sourcesAPI.remove(source.id);
        load();
      },
    });

  const rescan = async (source: AddedStorage) => {
    setLookingId(source.id);
    try {
      await sourcesAPI.rescan(source.id);
    } catch (cause) {
      notify({ message: messageOf(cause, "It couldn't be looked at again."), tone: "error" });
    } finally {
      setLookingId(null);
    }
  };

  return (
    <>
      {accounts.status === "loading" ? (
        <PaneLoading label="Cloud & remote storage" inline />
      ) : accounts.status === "failed" ? (
        <ErrorState
          inline
          title="Connected storage couldn't be listed"
          line={accounts.message}
          action={{ label: "Try again", variant: "secondary", onClick: load }}
        />
      ) : accounts.sources.length ? (
        accounts.sources.map((source) => (
          <ConnectedAccountRow
            key={source.id}
            source={source}
            working={working}
            looking={lookingId === source.id}
            onRescan={() => void rescan(source)}
            onChange={
              serviceNamed(source.origin.service as StorageService).signIn
                ? undefined
                : () => setChanging(source)
            }
            onRemove={() => remove(source)}
          />
        ))
      ) : (
        <SettingsRow
          label="No cloud or remote storage connected"
          description="Connect Google Drive, OneDrive, Dropbox, S3, WebDAV, or SFTP to browse them in Files."
        >
          {null}
        </SettingsRow>
      )}
      {adding ? <AddLocationDialog cloudOnly onClose={() => setAdding(false)} /> : null}
      {changing ? (
        <AddLocationDialog
          service={changing.origin.service as StorageService}
          change={changing}
          onClose={() => {
            setChanging(null);
            load();
          }}
        />
      ) : null}
      {dialog}
    </>
  );
}

function ConnectedAccountRow({
  source,
  working,
  looking,
  onRescan,
  onChange,
  onRemove,
}: {
  source: AddedStorage;
  working: boolean;
  looking: boolean;
  onRescan(): void;
  onChange?(): void;
  onRemove(): void;
}) {
  const spec = serviceNamed(source.origin.service as StorageService);
  const missing = leftOutLine(useLeftOut(source));
  const detail = [spec.title, lineOf(source), missing].filter(Boolean).join(", ");
  const verb = spec.signIn ? "Sign out" : "Remove";
  return (
    <SettingsRow
      label={source.name}
      description={detail}
      menu={
        <>
          <MenuItem
            icon={RefreshCw}
            label="Rescan"
            disabled={working || looking}
            onSelect={onRescan}
          />
          {onChange ? (
            <MenuItem icon={Pencil} label="Edit" disabled={working} onSelect={onChange} />
          ) : null}
          <MenuItem icon={Trash2} label={verb} danger disabled={working} onSelect={onRemove} />
        </>
      }
    >
      <StateMark
        kind={source.availability === "live" ? "done" : "waiting"}
        label={source.availability === "live" ? "Connected" : "Offline"}
      />
    </SettingsRow>
  );
}
