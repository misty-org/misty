import { Bot, Copy, RefreshCw, Send } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Badge,
  Button,
  CodeBlock,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  ListRow,
  Mark,
  OptionSelect,
  PaneLoading,
  RowGroup,
  Spinner,
  Surface,
  Text,
  Textarea,
  hasMark,
  notify,
} from "@misty/ui";
import {
  generateEnvironmentToml,
  normalizeDeviceKind,
  validateEnvironmentDraft,
  type ApprovalPolicyMode,
  type EnvironmentTomlDraft,
  type HostEnvironmentSummary,
  type HostProviderStatus,
} from "@/features/environment";
import {
  hostEnvironmentApply,
  hostEnvironmentGet,
  hostProvidersProbe,
} from "@/features/account/devices/host_transport";
import { invoke } from "@/native/invoke";
import { errorText } from "@/shared/lib/format";

const POLICY_OPTIONS: Array<{ value: ApprovalPolicyMode; label: string }> = [
  { value: "plan", label: "Plan (read-only)" },
  { value: "supervised", label: "Supervised" },
  { value: "accept_edits", label: "Accept edits" },
  { value: "auto", label: "Auto" },
  { value: "full_access", label: "Full access" },
];

const DEFAULT_PROVIDERS = ["claude", "codex", "grok", "gemini"];

function authTone(status: HostProviderStatus): "green" | "amber" | "red" | undefined {
  if (!status.installed) return "red";
  switch (status.authState) {
    case "signed_in":
      return "green";
    case "expired":
      return "amber";
    case "signed_out":
      return "red";
    default:
      return undefined;
  }
}

function authLabel(status: HostProviderStatus): string {
  if (!status.installed) return "Not installed";
  switch (status.authState) {
    case "signed_in":
      return "Signed in";
    case "expired":
      return "Expired";
    case "signed_out":
      return "Signed out";
    default:
      return "Unknown";
  }
}

function normalizeSummary(
  raw: Partial<HostEnvironmentSummary> | null | undefined,
  fallbackId: string,
  fallbackName: string,
): EnvironmentTomlDraft {
  return {
    deviceId: raw?.deviceId || fallbackId,
    deviceName: raw?.deviceName || fallbackName,
    kind: normalizeDeviceKind(raw?.kind ?? (fallbackId === "local" ? "local" : "remote")),
    root: raw?.root ?? "",
    sandboxProfile: raw?.sandboxProfile ?? "strict",
    approvalPolicy: (raw?.approvalPolicy as ApprovalPolicyMode) || "supervised",
    allowedFolders: Array.isArray(raw?.allowedFolders) ? raw!.allowedFolders : [],
    providers:
      Array.isArray(raw?.requiredProviders) && raw!.requiredProviders.length > 0
        ? raw!.requiredProviders
        : DEFAULT_PROVIDERS,
  };
}

function providerMark(id: string) {
  const key = `engine:${id}`;
  return hasMark(key) ? <Mark of={key} /> : <Bot />;
}

export function DeviceEnvironmentDialog({
  hostId,
  name,
  onClose,
}: {
  hostId: string | null;
  name: string;
  onClose(): void;
}) {
  const isLocal = hostId === "local";
  const [loading, setLoading] = useState(false);
  const [probing, setProbing] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [applyNotice, setApplyNotice] = useState<{
    accepted: boolean;
    pending: string[];
    blocked: string[];
  } | null>(null);
  const [providers, setProviders] = useState<HostProviderStatus[]>([]);
  const [draft, setDraft] = useState<EnvironmentTomlDraft>(() =>
    normalizeSummary(null, hostId ?? "remote", name || "Device"),
  );
  const [foldersText, setFoldersText] = useState("");
  const [providersText, setProvidersText] = useState(DEFAULT_PROVIDERS.join(", "));

  const loadAll = useCallback(
    async (refreshProbe = false) => {
      if (!hostId) return;
      setError("");
      if (refreshProbe) setProbing(true);
      else setLoading(true);
      try {
        const [summary, probeList] = await Promise.all([
          isLocal
            ? invoke<HostEnvironmentSummary>("host_environment_get")
            : hostEnvironmentGet(hostId),
          isLocal
            ? invoke<HostProviderStatus[]>("host_providers_probe", { refresh: refreshProbe })
            : hostProvidersProbe(hostId, refreshProbe).then((r) => r.providers ?? []),
        ]);
        const nextDraft = normalizeSummary(summary, hostId, name || "Device");
        setDraft(nextDraft);
        setFoldersText(nextDraft.allowedFolders.join("\n"));
        setProvidersText(nextDraft.providers.join(", "));
        setProviders(Array.isArray(probeList) ? probeList : []);
      } catch (err) {
        setError(errorText(err));
      } finally {
        setLoading(false);
        setProbing(false);
      }
    },
    [hostId, isLocal, name],
  );

  useEffect(() => {
    if (!hostId) return;
    setApplyNotice(null);
    void loadAll(false);
  }, [hostId, loadAll]);

  const effectiveDraft = useMemo<EnvironmentTomlDraft>(
    () => ({
      ...draft,
      allowedFolders: foldersText
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter(Boolean),
      providers: providersText
        .split(",")
        .map((part) => part.trim().toLowerCase())
        .filter(Boolean),
    }),
    [draft, foldersText, providersText],
  );

  const validationError = useMemo(() => validateEnvironmentDraft(effectiveDraft), [effectiveDraft]);
  const generatedToml = useMemo(() => generateEnvironmentToml(effectiveDraft), [effectiveDraft]);

  async function handleCopy() {
    try {
      await navigator.clipboard.writeText(generatedToml);
      notify({ message: "Copied environment.toml to clipboard" });
    } catch {
      notify({ tone: "error", message: "Couldn’t copy to clipboard" });
    }
  }

  async function handleApply() {
    if (!hostId || validationError) return;
    setSaving(true);
    setApplyNotice(null);
    try {
      const result = isLocal
        ? await invoke<{
            accepted: boolean;
            pendingLocalApprovals?: string[];
            blockedReasons?: string[];
          }>("host_environment_apply", { toml: generatedToml })
        : await hostEnvironmentApply(hostId, generatedToml);
      const pending = result.pendingLocalApprovals ?? [];
      const blocked = result.blockedReasons ?? [];
      setApplyNotice({ accepted: Boolean(result.accepted), pending, blocked });
      notify({
        tone: "neutral",
        message: result.accepted
          ? "Saved ~/.misty/environment.toml"
          : "Host restricted or held parts of environment.toml for local approval",
      });
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setSaving(false);
    }
  }

  return (
    <Dialog open={Boolean(hostId)} onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>{name || "Device"} — environment.toml</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          {loading ? (
            <PaneLoading label="Reading device environment" inline />
          ) : error ? (
            <div className="flex flex-col gap-2">
              <Text size="control" tone="danger">
                {error}
              </Text>
              <div>
                <Button variant="secondary" icon={RefreshCw} onClick={() => void loadAll(false)}>
                  Retry
                </Button>
              </div>
            </div>
          ) : (
            <>
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <Field label="Device ID">
                  <Input
                    value={draft.deviceId}
                    onChange={(e) => setDraft((prev) => ({ ...prev, deviceId: e.target.value }))}
                  />
                </Field>
                <Field label="Device name">
                  <Input
                    value={draft.deviceName}
                    onChange={(e) => setDraft((prev) => ({ ...prev, deviceName: e.target.value }))}
                  />
                </Field>
                <Field label="Location root">
                  <Input
                    placeholder="/srv/work/project"
                    value={draft.root}
                    onChange={(e) => setDraft((prev) => ({ ...prev, root: e.target.value }))}
                  />
                </Field>
                <Field label="Sandbox profile">
                  <Input
                    placeholder="strict"
                    value={draft.sandboxProfile}
                    onChange={(e) =>
                      setDraft((prev) => ({ ...prev, sandboxProfile: e.target.value }))
                    }
                  />
                </Field>
              </div>

              <div className="flex items-center justify-between gap-2">
                <div className="flex min-w-0 flex-col gap-0.5">
                  <Text size="control" weight="medium">
                    Approval policy
                  </Text>
                  <Text size="meta" tone="muted" wrap>
                    Hosts enforce their own ceiling — this request can never widen permissions.
                  </Text>
                </div>
                <OptionSelect
                  aria-label="Approval policy"
                  value={draft.approvalPolicy}
                  options={POLICY_OPTIONS}
                  className="w-44 shrink-0"
                  onValueChange={(next) =>
                    setDraft((prev) => ({ ...prev, approvalPolicy: next as ApprovalPolicyMode }))
                  }
                />
              </div>

              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <Field label="Allowed folders (one per line)">
                  <Textarea
                    value={foldersText}
                    onChange={(e) => setFoldersText(e.target.value)}
                    rows={3}
                    placeholder="/srv/work/project"
                  />
                </Field>
                <Field label="Expected CLIs (comma-separated)">
                  <Textarea
                    value={providersText}
                    onChange={(e) => setProvidersText(e.target.value)}
                    rows={3}
                    placeholder="claude, codex"
                  />
                </Field>
              </div>

              {validationError ? (
                <Text size="meta" tone="danger">
                  {validationError}
                </Text>
              ) : null}

              {applyNotice && !applyNotice.accepted ? (
                <Surface
                  tone="none"
                  edge="hairline"
                  radius="md"
                  className="flex flex-col gap-1 p-2.5"
                >
                  <Text size="control" weight="medium">
                    Pending local approval on host
                  </Text>
                  {applyNotice.blocked.map((reason) => (
                    <Text key={reason} size="meta" tone="muted">
                      {reason}
                    </Text>
                  ))}
                  {applyNotice.pending.length > 0 ? (
                    <Text size="meta" tone="muted">
                      Ungranted folders: {applyNotice.pending.join(", ")}
                    </Text>
                  ) : null}
                </Surface>
              ) : null}

              <div className="flex flex-col gap-2">
                <div className="flex items-center justify-between gap-2">
                  <Text size="control" weight="medium">
                    Installed agent CLIs (read-only probe)
                  </Text>
                  <div className="flex shrink-0 items-center gap-2">
                    {probing ? <Spinner label="Checking installed agent CLIs" size="sm" /> : null}
                    <Button
                      size="sm"
                      variant="secondary"
                      icon={RefreshCw}
                      disabled={probing}
                      onClick={() => void loadAll(true)}
                    >
                      Re-check
                    </Button>
                  </div>
                </div>
                <Text size="meta" tone="muted">
                  Misty never signs in remotely or copies API keys. Authenticate CLIs directly on
                  this host.
                </Text>
                {providers.length === 0 ? (
                  <Text size="meta" tone="muted">
                    No provider probe results reported yet.
                  </Text>
                ) : (
                  <RowGroup>
                    {providers.map((item) => (
                      <ListRow
                        key={item.id}
                        leading={providerMark(item.id)}
                        label={item.id}
                        description={item.setupHint || item.version || undefined}
                        trailing={<Badge tone={authTone(item)}>{authLabel(item)}</Badge>}
                      />
                    ))}
                  </RowGroup>
                )}
              </div>

              <div className="flex flex-col gap-1.5">
                <Text size="control" weight="medium">
                  Generated ~/.misty/environment.toml
                </Text>
                <CodeBlock code={generatedToml} />
              </div>
            </>
          )}
        </DialogBody>
        <DialogFooter className="flex items-center justify-between gap-2">
          <Button variant="secondary" onClick={onClose}>
            Close
          </Button>
          <div className="flex items-center gap-2">
            {saving ? <Spinner label="Sending environment.toml" size="sm" /> : null}
            <Button variant="secondary" icon={Copy} onClick={() => void handleCopy()}>
              Copy TOML
            </Button>
            <Button
              variant="primary"
              icon={Send}
              disabled={saving || Boolean(validationError) || loading || Boolean(error)}
              onClick={() => void handleApply()}
            >
              {isLocal ? "Save locally" : "Send request to host"}
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
