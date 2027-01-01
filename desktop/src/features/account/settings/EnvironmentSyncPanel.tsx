import { useMemo, useState } from "react";
import { Check, Download, Lock, RefreshCw, Upload } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  RowGroup,
  SettingsRow,
  Switch,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { computerDevicesOf, useHostsStore } from "@features/account/devices/remoteControl";
import {
  hostEnvironmentApply,
  hostEnvironmentGet,
} from "@features/account/devices/hostTransport";
import { directAppsAPI } from "@api/directApps";
import { mcpAPI } from "@features/agents/engine-config/mcp";
import { loadExtensionHubState } from "@features/settings/extensions/githubRepos";
import { generateEnvironmentToml, type ApprovalPolicyMode } from "@features/settings/environment";
import type { HostEnvironmentSummary } from "@misty/agent-kit/host/hostTypes";
import { invoke } from "@api/native/invoke";
import { errorText } from "@shared/lib/format";
import { hasTauriInternals } from "@shared/platform/tauri";

export interface NonSecretSyncBundle {
  version: 1;
  exportedAt: number;
  approvalPolicy: ApprovalPolicyMode;
  sandboxProfile: string;
  requiredProviders: string[];
  installedExtensionIds: string[];
  enabledMcpServerNames: string[];
  skillGovernanceMode: string;
  /** Strictly guaranteed empty — Misty never syncs API keys, tokens, cookies, or CLI sign-ins. */
  containsSecrets: false;
}

const SYNC_BUNDLE_KEY = "misty.environment.nonSecretSyncBundle.v1";

function sanitizeNames(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  return raw
    .map((entry) => String(entry ?? "").trim())
    .filter((name) => name.length > 0 && !/key|token|secret|password|auth/i.test(name));
}

const VALID_POLICIES: readonly ApprovalPolicyMode[] = [
  "plan",
  "supervised",
  "accept_edits",
  "auto",
  "full_access",
];

function isValidPolicy(value: unknown): value is ApprovalPolicyMode {
  return typeof value === "string" && VALID_POLICIES.includes(value as ApprovalPolicyMode);
}

export async function buildLocalNonSecretBundle(): Promise<NonSecretSyncBundle> {
  const [hub, managed, directApps] = await Promise.all([
    loadExtensionHubState().catch(() => ({
      installedIds: [] as string[],
      bindings: {},
      repos: [],
    })),
    mcpAPI.managedList().catch(() => ({ servers: [], disabledToolsByServer: {} })),
    directAppsAPI.list().catch(() => []),
  ]);
  let approvalPolicy: ApprovalPolicyMode = "supervised";
  let sandboxProfile = "strict";
  let requiredProviders = ["claude", "codex", "gemini"];
  try {
    const summary = await invoke<Partial<HostEnvironmentSummary>>("host_environment_get");
    if (isValidPolicy(summary?.approvalPolicy)) approvalPolicy = summary.approvalPolicy;
    if (summary?.sandboxProfile) sandboxProfile = summary.sandboxProfile;
    if (Array.isArray(summary?.requiredProviders) && summary.requiredProviders.length > 0) {
      requiredProviders = summary.requiredProviders;
    }
  } catch {}

  const installedExtensionIds = sanitizeNames(hub.installedIds);
  const enabledMcpServerNames = Array.from(
    new Set([
      ...installedExtensionIds.filter((id) => id.startsWith("mcp:") || id.startsWith("remote:")),
      ...sanitizeNames(
        managed.servers.filter((server) => server.enabled).map((server) => server.name),
      ),
      ...sanitizeNames(directApps.map((conn) => conn.name)),
    ]),
  );
  const skillGovernanceMode =
    window.localStorage.getItem("misty.skillStore.governance.v1") ?? "supervised";

  return {
    version: 1,
    exportedAt: Date.now(),
    approvalPolicy,
    sandboxProfile,
    requiredProviders,
    installedExtensionIds,
    enabledMcpServerNames,
    skillGovernanceMode,
    containsSecrets: false,
  };
}

export function EnvironmentSyncDialog({ open, onClose }: { open: boolean; onClose(): void }) {
  const devices = useHostsStore((s) => s.devices);
  const computers = useMemo(() => computerDevicesOf(devices), [devices]);
  const onlineComputers = useMemo(
    () =>
      computers.filter((c) =>
        Boolean((c.host_online ?? c.online) && c.remote_control && !c.revoked_at),
      ),
    [computers],
  );

  const [selectedIds, setSelectedIds] = useState<Record<string, boolean>>({});
  const [syncing, setSyncing] = useState(false);
  const [importJson, setImportJson] = useState("");
  const [showImport, setShowImport] = useState(false);
  const [lastSyncedAt, setLastSyncedAt] = useState<number | null>(() => {
    try {
      const raw = window.localStorage.getItem(SYNC_BUNDLE_KEY);
      const parsed = raw ? (JSON.parse(raw) as NonSecretSyncBundle) : null;
      return parsed?.exportedAt ?? null;
    } catch {
      return null;
    }
  });

  const handleSyncToTargets = async () => {
    setSyncing(true);
    try {
      const bundle = await buildLocalNonSecretBundle();
      window.localStorage.setItem(SYNC_BUNDLE_KEY, JSON.stringify(bundle));
      setLastSyncedAt(bundle.exportedAt);

      const targets = onlineComputers.filter((c) => selectedIds[c.id] !== false);
      let pushed = 0;
      const failed: string[] = [];
      for (const target of targets) {
        try {
          // Always fetch the target computer's current environment first so its root and allowed_folders are never wiped.
          const existing = await hostEnvironmentGet(target.id);
          const toml = generateEnvironmentToml({
            deviceId: existing.deviceId || target.id,
            deviceName: existing.deviceName || target.name || "Device",
            kind: existing.kind || "remote",
            root: existing.root ?? "",
            sandboxProfile: bundle.sandboxProfile || existing.sandboxProfile || "strict",
            approvalPolicy: bundle.approvalPolicy,
            allowedFolders: existing.allowedFolders ?? [],
            providers: bundle.requiredProviders,
          });
          await hostEnvironmentApply(target.id, toml);
          pushed += 1;
        } catch {
          failed.push(target.name || target.id);
        }
      }
      if (failed.length > 0) {
        notify({
          tone: "error",
          message: `Synced to ${pushed} computer${pushed === 1 ? "" : "s"}, skipped ${failed.join(", ")} (couldn’t read existing environment.toml).`,
        });
      } else {
        notify({
          message:
            pushed > 0
              ? `Synced non-secret settings to ${pushed} online computer${pushed === 1 ? "" : "s"} (0 keys or sign-ins included).`
              : "Saved non-secret settings snapshot locally. Connect another computer online to push it there.",
        });
      }
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    } finally {
      setSyncing(false);
    }
  };

  const handleCopySnapshot = async () => {
    try {
      const bundle = await buildLocalNonSecretBundle();
      await navigator.clipboard.writeText(JSON.stringify(bundle, null, 2));
      notify({ message: "Copied sanitized settings JSON (no keys or sign-ins)." });
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    }
  };

  const handleImportSnapshot = async () => {
    try {
      const parsed = JSON.parse(importJson) as Partial<NonSecretSyncBundle>;
      if (parsed.version !== 1 || parsed.containsSecrets !== false) {
        throw new Error("Expected a valid Misty non-secret settings bundle (v1).");
      }
      if (
        parsed.skillGovernanceMode === "frozen" ||
        parsed.skillGovernanceMode === "supervised" ||
        parsed.skillGovernanceMode === "self_evolving"
      ) {
        window.localStorage.setItem("misty.skillStore.governance.v1", parsed.skillGovernanceMode);
        if (hasTauriInternals()) {
          await invoke("skill_governance_set", { mode: parsed.skillGovernanceMode });
        }
      }
      if (hasTauriInternals()) {
        const current = await invoke<HostEnvironmentSummary>("host_environment_get");
        const nextPolicy = isValidPolicy(parsed.approvalPolicy)
          ? parsed.approvalPolicy
          : current.approvalPolicy;
        const nextProviders = Array.isArray(parsed.requiredProviders)
          ? sanitizeNames(parsed.requiredProviders)
          : [];
        const toml = generateEnvironmentToml({
          deviceId: current.deviceId || "local",
          deviceName: current.deviceName || "This computer",
          kind: current.kind || "personal",
          root: current.root ?? "",
          sandboxProfile:
            typeof parsed.sandboxProfile === "string" && parsed.sandboxProfile.trim()
              ? parsed.sandboxProfile.trim()
              : (current.sandboxProfile ?? "strict"),
          approvalPolicy: nextPolicy,
          allowedFolders: current.allowedFolders ?? [],
          providers: nextProviders.length > 0 ? nextProviders : current.requiredProviders,
        });
        await invoke("host_environment_apply", { toml });
      }
      window.localStorage.setItem(SYNC_BUNDLE_KEY, JSON.stringify(parsed));
      setLastSyncedAt(Date.now());
      setShowImport(false);
      setImportJson("");
      notify({
        message:
          "Imported and applied non-secret settings. Sign in locally on this computer for any agent CLI.",
      });
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>Same settings on all your computers</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <div className="flex items-center gap-2">
            <Badge tone="green">
              <Lock aria-hidden="true" />
              No keys or sign-ins ever synced
            </Badge>
            {lastSyncedAt ? (
              <Text size="caption" tone="muted">
                Last snapshot: {new Date(lastSyncedAt).toLocaleString()}
              </Text>
            ) : null}
          </div>
          <Text size="meta" tone="muted" wrap>
            Share which skills, MCP service names, expected agent CLIs, and approval/sandbox
            policies are turned on across your computers. API keys, vault secrets, cookies, and
            provider sign-ins are strictly stripped and remain local to each computer.
          </Text>

          {onlineComputers.length === 0 ? (
            <Text size="caption" tone="muted" wrap>
              No other computers are currently online with remote control enabled. You can still
              export or import a sanitized settings snapshot below.
            </Text>
          ) : (
            <RowGroup aria-label="Target computers">
              {onlineComputers.map((computer) => (
                <SettingsRow
                  key={computer.id}
                  label={computer.name || "Device"}
                  description={computer.platform}
                >
                  <Switch
                    aria-label={`Sync to ${computer.name || "Device"}`}
                    checked={selectedIds[computer.id] !== false}
                    onCheckedChange={(checked) =>
                      setSelectedIds((prev) => ({ ...prev, [computer.id]: checked }))
                    }
                  />
                </SettingsRow>
              ))}
            </RowGroup>
          )}

          {showImport ? (
            <div className="flex flex-col gap-2">
              <Textarea
                variant="code"
                rows={6}
                placeholder='Paste Misty non-secret settings JSON ("containsSecrets": false)…'
                value={importJson}
                onChange={(e) => setImportJson(e.target.value)}
              />
              <div className="flex justify-end gap-2">
                <Button size="sm" variant="quiet" onClick={() => setShowImport(false)}>
                  Cancel
                </Button>
                <Button
                  size="sm"
                  variant="primary"
                  icon={Check}
                  disabled={!importJson.trim()}
                  onClick={() => void handleImportSnapshot()}
                >
                  Apply imported settings
                </Button>
              </div>
            </div>
          ) : null}
        </DialogBody>
        <DialogFooter
          start={
            <div className="flex items-center gap-1.5">
              <Button
                size="sm"
                variant="secondary"
                icon={Download}
                onClick={() => void handleCopySnapshot()}
              >
                Copy JSON
              </Button>
              <Button
                size="sm"
                variant="secondary"
                icon={Upload}
                onClick={() => setShowImport((v) => !v)}
              >
                Import JSON
              </Button>
            </div>
          }
        >
          <Button variant="quiet" onClick={onClose}>
            Close
          </Button>
          <Button
            variant="primary"
            icon={RefreshCw}
            disabled={syncing}
            onClick={() => void handleSyncToTargets()}
          >
            Sync settings
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
