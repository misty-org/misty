import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  Field,
  Input,
  ListRow,
  ListRowSkeleton,
  notify,
  OptionSelect,
  RowGroupSection,
  Switch,
  Textarea,
} from "@misty/ui";
import { sourcesAPI, type CloudRequest, type Computer, type SftpServerKey } from "@/features/files";
import { openSystemExternalLink } from "@/shared/platform/open_external_link";
import { messageOf } from "@/features/spaces/file-manager/format";
import { SftpTrustDialog } from "./SftpTrustDialog";

type Kind = "folder" | "cloud" | "computer";

type FieldSpec = {
  key: string;
  label: string;
  secret?: boolean;
  long?: boolean;
  optional?: boolean;
  placeholder?: string;
};

const services: {
  value: string;
  label: string;
  fields: FieldSpec[];
  signIn?: boolean;
  rootPlaceholder?: string;
}[] = [
  {
    value: "s3",
    label: "S3 or S3-compatible",
    fields: [
      { key: "bucket", label: "Bucket" },
      { key: "region", label: "Region", optional: true, placeholder: "auto" },
      {
        key: "endpoint",
        label: "Endpoint",
        optional: true,
        placeholder: "https://…, for R2, B2, Wasabi or MinIO",
      },
      { key: "access_key_id", label: "Access key", secret: true },
      { key: "secret_access_key", label: "Secret key", secret: true },
    ],
  },
  {
    value: "gcs",
    label: "Google Cloud Storage",
    fields: [
      { key: "bucket", label: "Bucket" },
      { key: "credential", label: "Service account key", secret: true, long: true },
    ],
  },
  {
    value: "azblob",
    label: "Azure Blob Storage",
    fields: [
      { key: "container", label: "Container" },
      { key: "account_name", label: "Account name" },
      { key: "endpoint", label: "Endpoint", placeholder: "https://account.blob.core.windows.net" },
      { key: "account_key", label: "Account key", secret: true },
    ],
  },
  {
    value: "webdav",
    label: "WebDAV (a NAS or server)",
    fields: [
      { key: "endpoint", label: "Address", placeholder: "https://nas.local:5006" },
      { key: "username", label: "User", secret: true, optional: true },
      { key: "password", label: "Password", secret: true, optional: true },
    ],
  },
  {
    value: "sftp",
    label: "SFTP (a NAS or server)",
    rootPlaceholder: "Your home folder",
    fields: [
      { key: "endpoint", label: "Address", placeholder: "ssh://nas.local:22" },
      { key: "user", label: "User" },
      {
        key: "key",
        label: "Private key file",
        optional: true,
        placeholder: "The SSH agent's keys",
      },
      { key: "passphrase", label: "Key passphrase", secret: true, optional: true },
    ],
  },
  { value: "gdrive", label: "Google Drive", fields: [], signIn: true },
  { value: "onedrive", label: "OneDrive", fields: [], signIn: true },
  { value: "dropbox", label: "Dropbox", fields: [], signIn: true },
];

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

function CloudForm({ onDone, picker }: { onDone(): void; picker: ReactNode }) {
  const [offered, setOffered] = useState<string[]>([]);
  useEffect(() => {
    void sourcesAPI.cloudOffered().then(setOffered, () => undefined);
  }, []);
  const choices = useMemo(
    () => services.filter((service) => !service.signIn || offered.includes(service.value)),
    [offered],
  );
  const [service, setService] = useState("s3");
  const spec = services.find((each) => each.value === service) ?? services[0];
  const [name, setName] = useState("");
  const [root, setRoot] = useState("");
  const [values, setValues] = useState<Record<string, string>>({});
  const [contents, setContents] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState<{ server: SftpServerKey; request: CloudRequest } | null>(
    null,
  );

  const finish = async (request: CloudRequest) => {
    await sourcesAPI.addCloud(request);
    onDone();
  };

  const trust = async (server: SftpServerKey, request: CloudRequest) => {
    setAsking(null);
    setBusy(true);
    try {
      await sourcesAPI.sftpTrust(server.host, server.port, server.key);
      await finish(request);
    } catch (cause) {
      setError(messageOf(cause, "The storage couldn't be added."));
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
        const url = await sourcesAPI.cloudSignIn({ service, name: label, root, contents });
        await openSystemExternalLink(url);
        notify({ message: `Finish signing in to ${spec.label} in your browser.` });
        onDone();
        return;
      }
      const missing = spec.fields.find((field) => !field.optional && !values[field.key]?.trim());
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
      const request = { service, name: label, root, options, secrets, contents };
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
      setError(messageOf(cause, "The storage couldn't be added."));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <DialogBody>
        <div className="grid gap-4">
          {picker}
          <Field label="Storage">
            <OptionSelect
              value={service}
              options={choices.map(({ value, label }) => ({ value, label }))}
              onValueChange={(next) => {
                setService(next);
                setValues({});
                setError(null);
              }}
            />
          </Field>
          <Field label="Name">
            <Input
              value={name}
              placeholder={spec.label}
              onChange={(event) => setName(event.target.value)}
            />
          </Field>
          {spec.fields.map((field) => (
            <Field key={field.key} label={field.label}>
              {field.long ? (
                <Textarea
                  value={values[field.key] ?? ""}
                  onChange={(event) => setValues({ ...values, [field.key]: event.target.value })}
                />
              ) : (
                <Input
                  type={field.secret ? "password" : "text"}
                  value={values[field.key] ?? ""}
                  placeholder={field.placeholder}
                  onChange={(event) => setValues({ ...values, [field.key]: event.target.value })}
                />
              )}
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
          {spec.signIn ? "Sign in" : "Add"}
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

function ComputerList({ onDone, picker }: { onDone(): void; picker: ReactNode }) {
  const [computers, setComputers] = useState<Computer[] | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  useEffect(() => {
    void sourcesAPI
      .computers()
      .then(setComputers, (cause) =>
        setFailed(messageOf(cause, "Your other computers couldn't be reached.")),
      );
  }, []);
  const add = (computer: Computer, source: { id: string; name: string }) =>
    void sourcesAPI
      .addComputerSource(computer.device, source.id, `${source.name} on ${computer.name}`)
      .then(onDone, (cause) =>
        notify({ message: messageOf(cause, "That couldn't be added."), tone: "error" }),
      );
  return (
    <>
      <DialogBody>
        <div className="grid gap-4">
          {picker}
          {failed ? (
            <EmptyState inline title="Your other computers couldn't be reached" line={failed} />
          ) : computers === null ? (
            <ListRowSkeleton label="Your other computers" rows={3} />
          ) : computers.every((computer) => !computer.sources.length) ? (
            <EmptyState
              inline
              title="Nothing shared yet"
              line="On your other computer, right-click a location and choose Show on my other computers."
            />
          ) : (
            <div className="grid gap-4">
              {computers
                .filter((computer) => computer.sources.length)
                .map((computer) => (
                  <RowGroupSection key={computer.device} title={computer.name}>
                    {computer.sources.map((source) => (
                      <ListRow
                        key={source.id}
                        label={source.name}
                        trailing={
                          <Button size="sm" onClick={() => add(computer, source)}>
                            Add
                          </Button>
                        }
                      />
                    ))}
                  </RowGroupSection>
                ))}
            </div>
          )}
        </div>
      </DialogBody>
      <DialogFooter>
        <Button variant="quiet" onClick={onDone}>
          Close
        </Button>
      </DialogFooter>
    </>
  );
}

export function AddLocationDialog({ onClose }: { onClose(): void }) {
  const [kind, setKind] = useState<Kind>("folder");
  const picker = (
    <ChoiceGroup<Kind>
      label="Kind of place"
      value={kind}
      onChange={setKind}
      options={[
        { value: "folder", label: "This computer" },
        { value: "cloud", label: "Cloud or NAS" },
        { value: "computer", label: "Another computer" },
      ]}
    />
  );
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>Add location</DialogTitle>
        </DialogHeader>
        {kind === "folder" ? (
          <FolderForm onDone={onClose} picker={picker} />
        ) : kind === "cloud" ? (
          <CloudForm onDone={onClose} picker={picker} />
        ) : (
          <ComputerList onDone={onClose} picker={picker} />
        )}
      </DialogContent>
    </Dialog>
  );
}
