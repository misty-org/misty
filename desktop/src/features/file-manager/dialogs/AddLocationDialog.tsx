import { useCallback, useEffect, useState, type ReactNode } from "react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DisclosureButton,
  Field,
  Input,
  notify,
  OptionSelect,
  SecretField,
  Surface,
  Switch,
  Text,
} from "@misty-ui/desktop";
import {
  disk,
  sourcesAPI,
  type CloudClients,
  type CloudClientsChange,
  type CloudRequest,
  type SftpServerKey,
} from "@/features/file-access";
import { openSystemExternalLink } from "@/shared/platform/openExternalLink";
import { messageOf } from "@/features/file-manager/format";
import {
  serviceNamed,
  services,
  type AddedStorage,
  type StorageService,
} from "@/features/file-manager/settings/storageServices";
import { startSignIn, type FailedSignIn } from "@/features/file-manager/settings/signIns";
import { SftpTrustDialog } from "./SftpTrustDialog";

type Kind = "folder" | "cloud";
/** With an id, it changes that place and keeps the secrets it leaves out. */
type PlaceRequest = CloudRequest & { id?: string };

function FolderForm({ onDone, picker }: { onDone(): void; picker: ReactNode }) {
  const [path, setPath] = useState("");
  const [contents, setContents] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const add = async () => {
    if (!path.trim()) return setError("Write the folder's full path.");
    setBusy(true);
    try {
      await sourcesAPI.addFolder(path.trim(), contents);
      onDone();
    } catch (cause) {
      setError(messageOf(cause, "The folder couldn't be added."));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <DialogBody>
        <div className="grid gap-4">
          {picker}
          <Field label="Folder or network share" error={error ?? undefined}>
            <Input
              value={path}
              placeholder="/Volumes/Share"
              onChange={(event) => {
                setPath(event.target.value);
                setError(null);
              }}
            />
          </Field>
          <Field label="Search what's inside" layout="inline">
            <Switch checked={contents} onCheckedChange={setContents} />
          </Field>
        </div>
      </DialogBody>
      <DialogFooter>
        <Button variant="quiet" onClick={onDone}>
          Cancel
        </Button>
        <Button variant="primary" disabled={busy} onClick={() => void add()}>
          Add
        </Button>
      </DialogFooter>
    </>
  );
}

type OAuthSpec = {
  idKey: "gdriveClientId" | "onedriveClientId" | "dropboxClientId";
  idLabel: string;
  how: string;
  secret?: boolean;
};

const oauthSpecs: Partial<Record<StorageService, OAuthSpec>> = {
  gdrive: {
    idKey: "gdriveClientId",
    idLabel: "Client ID",
    how: "In Google Cloud Console, turn on the Google Drive API and create a Desktop app OAuth client.",
    secret: true,
  },
  onedrive: {
    idKey: "onedriveClientId",
    idLabel: "Application ID",
    how: "In Microsoft Entra admin center, register an app with redirect http://localhost/callback.",
  },
  dropbox: {
    idKey: "dropboxClientId",
    idLabel: "App key",
    how: "In Dropbox App Console, create an app with redirect http://127.0.0.1:53682/callback.",
  },
};

function CloudForm({
  onDone,
  picker,
  only,
  failed,
  change,
}: {
  onDone(): void;
  picker?: ReactNode;
  only?: StorageService;
  failed?: FailedSignIn;
  change?: AddedStorage;
}) {
  const [service, setService] = useState<StorageService>(only ?? failed?.service ?? "gdrive");
  const spec = serviceNamed(service);
  const oauth = oauthSpecs[service];
  const [clients, setClients] = useState<CloudClients | null>(null);
  const [credsOpen, setCredsOpen] = useState(false);
  const [clientIdDraft, setClientIdDraft] = useState("");
  const [name, setName] = useState(change?.name ?? failed?.name ?? "");
  const [root, setRoot] = useState(change?.origin.root ?? failed?.root ?? "");
  const [values, setValues] = useState<Record<string, string>>(change?.origin.options ?? {});
  const [contents, setContents] = useState(change?.contents ?? failed?.contents ?? false);
  const [error, setError] = useState<string | null>(failed?.error ?? null);
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState<{ server: SftpServerKey; request: PlaceRequest } | null>(
    null,
  );

  const loadClients = useCallback(() => {
    void disk.cloudClients().then(setClients, () => undefined);
  }, []);
  useEffect(loadClients, [loadClients]);

  useEffect(() => {
    if (!oauth || !clients) return;
    const savedId = clients[oauth.idKey] ?? "";
    setClientIdDraft(savedId);
    setCredsOpen(!savedId);
  }, [clients, oauth]);

  const saveClient = async (patch: CloudClientsChange) => {
    const next = await disk.setCloudClients(patch);
    setClients(next);
  };

  const failure = `The storage couldn't be ${change ? "changed" : "added"}.`;
  const finish = async (request: PlaceRequest) => {
    await sourcesAPI.addCloud(request);
    onDone();
  };

  const trust = async (server: SftpServerKey, request: PlaceRequest) => {
    setAsking(null);
    setBusy(true);
    try {
      await sourcesAPI.sftpTrust(server.host, server.port, server.key);
      await finish(request);
    } catch (cause) {
      setError(messageOf(cause, failure));
    } finally {
      setBusy(false);
    }
  };

  const add = async () => {
    const label = name.trim() || spec.label;
    setBusy(true);
    setError(null);
    try {
      if (spec.signIn) {
        if (oauth) {
          const trimmedId = clientIdDraft.trim();
          if (trimmedId && trimmedId !== (clients?.[oauth.idKey] ?? "")) {
            await saveClient({ [oauth.idKey]: trimmedId });
          }
          if (!trimmedId && !clients?.[oauth.idKey]) {
            setCredsOpen(true);
            setError(`Enter your ${oauth.idLabel} under OAuth app credentials first.`);
            return;
          }
        }
        const url = await startSignIn(
          { service, name: label, root, contents },
          only ? "settings" : "files",
        );
        await openSystemExternalLink(url);
        notify({ message: `Finish signing in to ${spec.label} in your browser.` });
        onDone();
        return;
      }
      const missing = spec.fields.find(
        (field) => !field.optional && !(change && field.secret) && !values[field.key]?.trim(),
      );
      if (missing) {
        setError(`Fill in ${missing.label.toLowerCase()}.`);
        return;
      }
      const options: Record<string, string> = {};
      const secrets: Record<string, string> = {};
      for (const field of spec.fields) {
        const value = values[field.key]?.trim();
        if (value) (field.secret ? secrets : options)[field.key] = value;
      }
      const request: PlaceRequest = { service, name: label, root, options, secrets, contents };
      if (change) request.id = change.id;
      if (service === "sftp") {
        const server = await sourcesAPI.sftpServerKey(options.endpoint ?? "");
        if (server.standing === "changed") {
          setError(
            "This server's key isn't the one this computer knows for it, so Misty won't connect.",
          );
          return;
        }
        if (server.standing === "unknown") {
          setAsking({ server, request });
          return;
        }
      }
      await finish(request);
    } catch (cause) {
      setError(messageOf(cause, failure));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <DialogBody>
        <div className="grid gap-4">
          {picker}
          {only ? null : (
            <Field label="Storage">
              <OptionSelect
                value={service}
                options={services.map(({ value, label }) => ({ value, label }))}
                onValueChange={(next) => {
                  setService(next as StorageService);
                  setValues({});
                  setError(null);
                }}
              />
            </Field>
          )}
          <Field label="Name">
            <Input
              value={name}
              placeholder={spec.label}
              onChange={(event) => setName(event.target.value)}
            />
          </Field>
          {spec.fields.map((field) => (
            <Field key={field.key} label={field.label}>
              <Input
                type={field.secret ? "password" : "text"}
                autoComplete="off"
                value={values[field.key] ?? ""}
                placeholder={change && field.secret ? "Leave empty to keep it" : field.placeholder}
                onChange={(event) => setValues({ ...values, [field.key]: event.target.value })}
              />
            </Field>
          ))}
          <Field label="Folder inside it" error={error ?? undefined}>
            <Input
              value={root}
              placeholder={spec.rootPlaceholder ?? "/"}
              onChange={(event) => setRoot(event.target.value)}
            />
          </Field>
          <Field label="Search what's inside" layout="inline">
            <Switch checked={contents} onCheckedChange={setContents} />
          </Field>
          {oauth ? (
            <div className="grid gap-2">
              <DisclosureButton open={credsOpen} onClick={() => setCredsOpen((open) => !open)}>
                OAuth app credentials
              </DisclosureButton>
              {credsOpen ? (
                <Surface tone="faint" edge="hairline" radius="lg" className="grid gap-3 p-3">
                  <Text size="meta" tone="muted" wrap>
                    {oauth.how}
                  </Text>
                  <Field label={oauth.idLabel}>
                    <Input
                      value={clientIdDraft}
                      placeholder={`Paste ${oauth.idLabel}`}
                      onChange={(event) => setClientIdDraft(event.target.value)}
                      onBlur={() => {
                        const trimmed = clientIdDraft.trim();
                        if (trimmed !== (clients?.[oauth.idKey] ?? "")) {
                          void saveClient({ [oauth.idKey]: trimmed }).catch((cause: unknown) =>
                            notify({
                              message: messageOf(cause, "That couldn't be saved."),
                              tone: "error",
                            }),
                          );
                        }
                      }}
                    />
                  </Field>
                  {oauth.secret ? (
                    <Field label="Client secret">
                      <SecretField
                        label="Google client secret"
                        placeholder="Paste the secret"
                        saved={Boolean(clients?.gdriveSecretSaved)}
                        disabled={busy}
                        onSave={(value) => saveClient({ gdriveClientSecret: value })}
                        onRemove={() => saveClient({ gdriveClientSecret: "" })}
                      />
                    </Field>
                  ) : null}
                </Surface>
              ) : null}
            </div>
          ) : null}
        </div>
      </DialogBody>
      <DialogFooter>
        <Button variant="quiet" onClick={onDone}>
          Cancel
        </Button>
        <Button variant="primary" disabled={busy} onClick={() => void add()}>
          {change ? "Save" : spec.signIn ? "Sign in" : "Add"}
        </Button>
      </DialogFooter>
      <SftpTrustDialog
        server={asking?.server ?? null}
        onTrust={(server) => asking && void trust(server, asking.request)}
        onCancel={() => setAsking(null)}
      />
    </>
  );
}

export function AddLocationDialog({
  service,
  cloudOnly = false,
  failed,
  change,
  onClose,
}: {
  /** Adds an account of this service only, as its own section in Settings does. */
  service?: StorageService;
  /** Opens directly on cloud and remote storage without the local folder switcher. */
  cloudOnly?: boolean;
  /** A sign-in that didn't finish: it opens on what was filled in then, with what went wrong. */
  failed?: FailedSignIn;
  /** Changes this account of `service` instead of adding one. */
  change?: AddedStorage;
  onClose(): void;
}) {
  const [kind, setKind] = useState<Kind>(cloudOnly || failed ? "cloud" : "folder");
  const picker = (
    <ChoiceGroup<Kind>
      label="Kind of place"
      value={kind}
      onChange={setKind}
      options={[
        { value: "folder", label: "This computer" },
        { value: "cloud", label: "Cloud or NAS" },
      ]}
    />
  );
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent aria-describedby={undefined} layout="scroll">
        <DialogHeader>
          <DialogTitle>
            {change
              ? `Change ${change.name}`
              : service
                ? `Add ${serviceNamed(service).title}`
                : cloudOnly
                  ? "Add cloud or remote storage"
                  : "Add location"}
          </DialogTitle>
        </DialogHeader>
        {service || cloudOnly ? (
          <CloudForm onDone={onClose} only={service} failed={failed} change={change} />
        ) : kind === "folder" ? (
          <FolderForm onDone={onClose} picker={picker} />
        ) : (
          <CloudForm onDone={onClose} picker={picker} failed={failed} />
        )}
      </DialogContent>
    </Dialog>
  );
}
