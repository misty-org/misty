import { useState, type ReactNode } from "react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  notify,
  OptionSelect,
  Switch,
} from "@misty/ui";
import { sourcesAPI, type CloudRequest, type SftpServerKey } from "@/features/file-access";
import { openSystemExternalLink } from "@/shared/platform/open_external_link";
import { messageOf } from "@/features/file-manager/format";
import {
  serviceNamed,
  services,
  type AddedStorage,
  type StorageService,
} from "@/features/file-manager/settings/storage_services";
import { startSignIn, type FailedSignIn } from "@/features/file-manager/settings/sign_ins";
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
  const [service, setService] = useState<StorageService>(only ?? failed?.service ?? "s3");
  const spec = serviceNamed(service);
  const [name, setName] = useState(change?.name ?? failed?.name ?? "");
  const [root, setRoot] = useState(change?.origin.root ?? failed?.root ?? "");
  const [values, setValues] = useState<Record<string, string>>(change?.origin.options ?? {});
  const [contents, setContents] = useState(change?.contents ?? failed?.contents ?? false);
  const [error, setError] = useState<string | null>(failed?.error ?? null);
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState<{ server: SftpServerKey; request: PlaceRequest } | null>(
    null,
  );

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
  failed,
  change,
  onClose,
}: {
  /** Adds an account of this service only, as its own section in Settings does. */
  service?: StorageService;
  /** A sign-in that didn't finish: it opens on what was filled in then, with what went wrong. */
  failed?: FailedSignIn;
  /** Changes this account of `service` instead of adding one. */
  change?: AddedStorage;
  onClose(): void;
}) {
  const [kind, setKind] = useState<Kind>(failed ? "cloud" : "folder");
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
      <DialogContent aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>
            {change
              ? `Change ${change.name}`
              : service
                ? `Add ${serviceNamed(service).title}`
                : "Add location"}
          </DialogTitle>
        </DialogHeader>
        {service ? (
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
