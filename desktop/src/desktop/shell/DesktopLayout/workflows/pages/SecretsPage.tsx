import { useEffect, useState } from "react";
import { FileSpreadsheet, History, KeyRound, Plus, RotateCw, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  CollectionFilterMenu,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  Field,
  Input,
  MenuItem,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Text,
  Textarea,
  notify,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { askHost, attempt } from "@/desktop/shell/DesktopLayout/workflows/workflowHost";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";
import { Listing, matching, Name, Quiet } from "./Listing";
import { SignInTabs } from "./PlaceTabs";
import {
  readSecretMetadataMap,
  removeSecretMetadata,
  upsertSecretMetadata,
  type LocalSecretMetadata,
  type SecretEnvironment,
} from "@/features/agents/secretMetadata";

const ENVIRONMENTS: readonly { value: SecretEnvironment; label: string }[] = [
  { value: "default", label: "Default" },
  { value: "development", label: "Development" },
  { value: "staging", label: "Staging" },
  { value: "production", label: "Production" },
];

function SecretDialog({
  name: kept,
  meta,
  onSaved,
  onClose,
}: {
  name: string;
  meta?: LocalSecretMetadata;
  onSaved(): void;
  onClose(): void;
}) {
  const [name, setName] = useState(kept);
  const [value, setValue] = useState("");
  const [environment, setEnvironment] = useState<SecretEnvironment>(meta?.environment ?? "default");
  const [domainsText, setDomainsText] = useState((meta?.allowedDomains ?? []).join(", "));
  const [note, setNote] = useState("");
  const ready = Boolean(name && (value || kept));

  const save = () =>
    void attempt(async () => {
      const allowedDomains = domainsText
        .split(",")
        .map((d) => d.trim().toLowerCase())
        .filter(Boolean);
      if (value) {
        await askHost("secret.set", { name, value, allowedDomains });
      } else {
        await askHost("secret.domains.set", { name, allowedDomains });
      }
      upsertSecretMetadata(name, {
        environment,
        allowedDomains,
        bumpVersion: Boolean(value),
        note: note.trim() || (kept && value ? "Rotated secret" : "Added"),
      });
      notify({
        message:
          kept && value
            ? `Rotated ${name} (v${(meta?.currentVersion ?? 0) + 1}).`
            : `Saved ${name}.`,
      });
      onSaved();
      onClose();
    });

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="md">
        <form
          className="contents"
          onSubmit={(event) => {
            event.preventDefault();
            if (ready) save();
          }}
        >
          <DialogHeader>
            <DialogTitle>
              {kept ? `${kept} (v${meta?.currentVersion ?? 1})` : "New secret"}
            </DialogTitle>
            <DialogDescription>
              Sealed in this computer’s vault and never synced to the server. Workflows and agents
              use it by name without seeing the value.
            </DialogDescription>
          </DialogHeader>
          <DialogBody>
            <div className="flex flex-col gap-3">
              <Field label="Name">
                <Input
                  autoFocus={!kept}
                  disabled={Boolean(kept)}
                  placeholder="API_KEY"
                  value={name}
                  onChange={(event) =>
                    setName(event.target.value.replace(/[^\w]/g, "_").replace(/^\d+/, ""))
                  }
                />
              </Field>
              <Field
                label={
                  kept ? "New value (leave blank to update domains/environment only)" : "Value"
                }
              >
                <Input
                  type="password"
                  autoComplete="off"
                  autoFocus={Boolean(kept)}
                  placeholder={kept ? "Enter new value to rotate…" : "Paste secret value…"}
                  value={value}
                  onChange={(event) => setValue(event.target.value)}
                />
              </Field>
              <Field label="Environment">
                <Select
                  value={environment}
                  onValueChange={(v) => setEnvironment(v as SecretEnvironment)}
                >
                  <SelectTrigger aria-label="Secret environment">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {ENVIRONMENTS.map((env) => (
                      <SelectItem key={env.value} value={env.value} label={env.label} />
                    ))}
                  </SelectContent>
                </Select>
              </Field>
              <Field
                label="Allowed domains (optional, comma-separated)"
                hint="Restricts brokered HTTP injection to these hostnames."
              >
                <Input
                  value={domainsText}
                  placeholder="api.github.com, api.linear.app"
                  onChange={(e) => setDomainsText(e.target.value)}
                />
              </Field>
              {value ? (
                <Field label="Version note (optional)">
                  <Input
                    value={note}
                    placeholder="e.g. Quarterly key rotation"
                    onChange={(e) => setNote(e.target.value)}
                  />
                </Field>
              ) : null}
              {meta?.versions.length ? (
                <div className="flex flex-col gap-1 border-t border-[var(--workbench-divider)] pt-2">
                  <div className="flex items-center gap-1.5">
                    <Text bare tone="muted">
                      <History aria-hidden="true" />
                    </Text>
                    <Text size="caption" weight="medium">
                      Version history ({meta.versions.length})
                    </Text>
                  </div>
                  <div className="flex max-h-28 flex-col gap-1 overflow-y-auto">
                    {meta.versions.map((ver) => (
                      <div key={ver.version} className="flex items-center justify-between">
                        <Text size="caption">
                          {[`v${ver.version}`, ver.note].filter(Boolean).join(", ")}
                        </Text>
                        <Text size="caption" tone="muted">
                          {new Date(ver.updatedAt).toLocaleString()}
                        </Text>
                      </div>
                    ))}
                  </div>
                </div>
              ) : null}
            </div>
          </DialogBody>
          <DialogFooter>
            <Button variant="secondary" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={!ready}>
              {kept ? (value ? "Rotate" : "Save") : "Add"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function BulkSecretsDialog({
  environment,
  onSaved,
  onClose,
}: {
  environment: SecretEnvironment;
  onSaved(): void;
  onClose(): void;
}) {
  const [rawEnv, setRawEnv] = useState("");
  const [domainsText, setDomainsText] = useState("");
  const [busy, setBusy] = useState(false);

  const applyBulk = async () => {
    const lines = rawEnv.split("\n");
    const pairs: Array<[string, string]> = [];
    for (const rawLine of lines) {
      const line = rawLine.trim();
      if (!line || line.startsWith("#")) continue;
      const eq = line.indexOf("=");
      if (eq <= 0) continue;
      const key = line
        .slice(0, eq)
        .trim()
        .replace(/^export\s+/i, "")
        .replace(/[^\w]/g, "_")
        .replace(/^\d+/, "");
      let val = line.slice(eq + 1).trim();
      if (
        (val.startsWith('"') && val.endsWith('"')) ||
        (val.startsWith("'") && val.endsWith("'"))
      ) {
        val = val.slice(1, -1);
      }
      if (key && val) pairs.push([key, val]);
    }
    if (pairs.length === 0) {
      notify({ tone: "error", message: "Paste at least one KEY=VALUE line." });
      return;
    }
    setBusy(true);
    try {
      const allowedDomains = domainsText
        .split(",")
        .map((d) => d.trim().toLowerCase())
        .filter(Boolean);
      for (const [key, value] of pairs) {
        await askHost("secret.set", { name: key, value, allowedDomains });
        upsertSecretMetadata(key, {
          environment,
          allowedDomains,
          bumpVersion: true,
          note: "Bulk import",
        });
      }
      notify({ message: `Sealed ${pairs.length} secrets locally on this computer.` });
      onSaved();
      onClose();
    } catch (cause) {
      notify({
        tone: "error",
        message: cause instanceof Error ? cause.message : "Bulk import failed.",
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={(next) => !next && !busy && onClose()}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Bulk add / rotate secrets</DialogTitle>
          <DialogDescription>
            Paste KEY=VALUE lines (like a .env snippet). Each value is sealed directly in this
            computer’s vault and never synced.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-3">
            <Field label="Secrets (KEY=VALUE, one per line)">
              <Textarea
                variant="code"
                rows={7}
                value={rawEnv}
                disabled={busy}
                placeholder={"OPENAI_API_KEY=sk-...\nLINEAR_TOKEN=lin_api_..."}
                onChange={(e) => setRawEnv(e.target.value)}
              />
            </Field>
            <Field label="Allowed domains for all imported keys (optional)">
              <Input
                value={domainsText}
                disabled={busy}
                placeholder="api.openai.com, api.linear.app"
                onChange={(e) => setDomainsText(e.target.value)}
              />
            </Field>
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={busy || !rawEnv.trim()}
            onClick={() => void applyBulk()}
          >
            Seal all
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Keys and passwords blocks and agents can use on this computer without seeing them again. */
export function SecretsPage() {
  const { items, problem, reload } = useList("secrets");
  const [search, setSearch] = useState("");
  const [envFilter, setEnvFilter] = useState<SecretEnvironment | "all">("all");
  const [open, setOpen] = useState<string | null>(null);
  const [bulkOpen, setBulkOpen] = useState(false);
  const [metaMap, setMetaMap] = useState<Record<string, LocalSecretMetadata>>(() =>
    readSecretMetadataMap(),
  );
  const { confirm, dialog } = useConfirmDelete();

  const syncHostDomains = async () => {
    try {
      const hostMeta = (await askHost("secrets.meta", {})) as Array<{
        name: string;
        allowedDomains?: string[];
      }>;
      if (Array.isArray(hostMeta)) {
        for (const row of hostMeta) {
          if (row.name && Array.isArray(row.allowedDomains)) {
            upsertSecretMetadata(row.name, { allowedDomains: row.allowedDomains });
          }
        }
        setMetaMap(readSecretMetadataMap());
      }
    } catch {}
  };

  useEffect(() => {
    void syncHostDomains();
  }, [items?.length]);

  const refreshMeta = () => {
    setMetaMap(readSecretMetadataMap());
    void reload();
    void syncHostDomains();
  };

  const rows = (items ?? [])
    .map((name) => ({
      id: name,
      name,
      meta: metaMap[name],
    }))
    .filter((row) =>
      envFilter === "all" ? true : (row.meta?.environment ?? "default") === envFilter,
    );

  return (
    <>
      <Listing
        title="Secrets"
        tabs={<SignInTabs at="secrets" />}
        items={matching(rows, search)}
        problem={problem}
        reload={refreshMeta}
        search={search}
        onSearch={setSearch}
        onOpen={({ name }) => setOpen(name)}
        columns={[
          { title: "Name", show: ({ name }) => <Name>{name}</Name> },
          {
            title: "Environment",
            show: ({ meta }) => <Badge>{meta?.environment ?? "default"}</Badge>,
          },
          {
            title: "Version",
            show: ({ meta }) => <Quiet>{`v${meta?.currentVersion ?? 1}`}</Quiet>,
          },
          {
            title: "Allowed domains",
            show: ({ meta }) => (
              <Quiet>
                {meta?.allowedDomains.length ? meta.allowedDomains.join(", ") : "Any allowed"}
              </Quiet>
            ),
          },
          { title: "In a block", show: ({ name }) => <Quiet>{`{{${name}}}`}</Quiet> },
        ]}
        actions={
          <div className="flex items-center gap-1.5">
            <CollectionFilterMenu
              label="Filter secrets"
              active={envFilter !== "all"}
              onReset={() => setEnvFilter("all")}
              groups={[
                {
                  label: "Environment",
                  value: envFilter,
                  defaultValue: "all",
                  onChange: (next) => setEnvFilter(next as SecretEnvironment | "all"),
                  options: [{ value: "all", label: "All environments" }, ...ENVIRONMENTS],
                },
              ]}
            />
            <Button variant="secondary" icon={FileSpreadsheet} onClick={() => setBulkOpen(true)}>
              Bulk edit
            </Button>
            <Button variant="primary" icon={Plus} onClick={() => setOpen("")}>
              New secret
            </Button>
          </div>
        }
        empty={<EmptyState icon={KeyRound} title="No secrets yet" />}
        menu={({ name }) => (
          <>
            <MenuItem icon={RotateCw} label="Rotate / edit" onSelect={() => setOpen(name)} />
            <MenuItem
              icon={Trash2}
              label="Delete"
              danger
              onSelect={() =>
                void confirm({
                  title: "Delete this secret?",
                  what: `Workflows and agents that use ${name} stop working until it is added again.`,
                  onConfirm: async () => {
                    await askHost("secret.delete", { name });
                    removeSecretMetadata(name);
                    refreshMeta();
                  },
                })
              }
            />
          </>
        )}
      />
      {dialog}
      {open !== null ? (
        <SecretDialog
          name={open}
          meta={open ? metaMap[open] : undefined}
          onSaved={refreshMeta}
          onClose={() => setOpen(null)}
        />
      ) : null}
      {bulkOpen ? (
        <BulkSecretsDialog
          environment={envFilter === "all" ? "default" : envFilter}
          onSaved={refreshMeta}
          onClose={() => setBulkOpen(false)}
        />
      ) : null}
    </>
  );
}
