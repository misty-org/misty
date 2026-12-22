import { useEffect, useState } from "react";
import { KeyRound } from "lucide-react";
import {
  Button,
  EmptyState,
  HubEntryRow,
  HubFilterChips,
  HubInspector,
  HubRegistryLayout,
  HubSection,
  Switch,
  Text,
  notify,
} from "@misty/ui";
import { McpSecretDialog } from "@/features/engine-config/mcp/McpSecretDialog";
import { readonlyReasonText } from "@/features/engine-config/mcp/copy";
import { engineLabel } from "@/features/engine-config/mcp/secret_reference";
import type { McpConfigEntry } from "@/features/engine-config/mcp/types";
import { useMcpInventory } from "@/features/engine-config/mcp/use_mcp_inventory";
import { useOnePasswordAccount } from "@/features/engine-config/onepassword_account";
import {
  OFFICIAL_REMOTE_MCP_DIRECTORY,
  type RemoteMcpDirectoryEntry,
} from "@/features/plugins/mcp_directory";
import type { DirectAppConnection } from "@/features/plugins/use_unified_extensions";
import { isMobileApp } from "@/shared/platform/mobile";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { markForEngine, markForMcp } from "./brand_helpers";

function shortTarget(entry: McpConfigEntry): string | null {
  if (entry.url) {
    try {
      return new URL(entry.url).hostname;
    } catch {
      return entry.transport;
    }
  }
  if (entry.command) {
    return entry.command.split(/[\\/]/).filter(Boolean).pop() ?? entry.command;
  }
  return entry.transport;
}

export function HubMcpView({
  query,
  refreshToken,
  connectedApps,
  onConnectMcp,
  onDisconnectMcp,
  initialSelectedId,
}: {
  query: string;
  refreshToken: number;
  connectedApps: readonly DirectAppConnection[];
  onConnectMcp: (entry: RemoteMcpDirectoryEntry) => Promise<void>;
  onDisconnectMcp: (id: string) => Promise<void>;
  initialSelectedId?: string | null;
}) {
  const native = hasTauriInternals();
  const { inventory, reload, setEnabled, pendingId } = useMcpInventory(null);
  const savedOnePasswordAccount = useOnePasswordAccount("default");
  const [secretOpen, setSecretOpen] = useState(false);
  const [category, setCategory] = useState<string>("All");
  const [selectedKey, setSelectedKey] = useState<string>(initialSelectedId ?? "remote:linear");
  const [mobileOpen, setMobileOpen] = useState(false);
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);

  useEffect(() => {
    if (refreshToken > 0) void reload();
  }, [refreshToken, reload]);

  useEffect(() => {
    if (initialSelectedId) {
      setSelectedKey(initialSelectedId);
      setMobileOpen(true);
    }
  }, [initialSelectedId]);

  const localEntries = (inventory?.engines ?? []).flatMap((engine) => engine.config.entries);
  const categories = [
    "All",
    ...(localEntries.length ? ["Local CLI"] : []),
    ...new Set(OFFICIAL_REMOTE_MCP_DIRECTORY.map((entry) => entry.category)),
  ];

  const q = query.trim().toLowerCase();
  const filteredRemote = OFFICIAL_REMOTE_MCP_DIRECTORY.filter((entry) => {
    if (category === "Local CLI") return false;
    if (category !== "All" && entry.category !== category) return false;
    if (!q) return true;
    return `${entry.name} ${entry.publisher} ${entry.description} ${entry.category}`
      .toLowerCase()
      .includes(q);
  });

  const filteredLocal = localEntries.filter((entry) => {
    if (category !== "All" && category !== "Local CLI") return false;
    if (!q) return true;
    return `${entry.name} ${engineLabel[entry.engine]} ${shortTarget(entry) ?? ""}`
      .toLowerCase()
      .includes(q);
  });

  const selectedRemote = selectedKey.startsWith("remote:")
    ? OFFICIAL_REMOTE_MCP_DIRECTORY.find((item) => `remote:${item.id}` === selectedKey)
    : undefined;
  const selectedLocal = selectedKey.startsWith("local:")
    ? localEntries.find((item) => `local:${item.id}` === selectedKey)
    : undefined;
  const selectedConnection = selectedRemote
    ? connectedApps.find((app) => app.url === selectedRemote.url)
    : undefined;

  const handleConnect = async (entry: RemoteMcpDirectoryEntry) => {
    setBusyKey(`remote:${entry.id}`);
    setActionError(null);
    try {
      await onConnectMcp(entry);
    } catch (cause) {
      setActionError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusyKey(null);
    }
  };

  const handleDisconnect = async (conn: DirectAppConnection) => {
    setBusyKey(selectedKey);
    setActionError(null);
    try {
      await onDisconnectMcp(conn.id);
      notify({ message: `Disconnected ${conn.name}.` });
    } catch (cause) {
      setActionError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusyKey(null);
    }
  };

  const inspector = selectedRemote ? (
    <HubInspector
      itemKey={`remote:${selectedRemote.id}`}
      title={selectedRemote.name}
      subtitle={`${selectedRemote.publisher} · OAuth 2.1`}
      source="Remote MCP"
      summary={selectedRemote.description}
      mark={markForMcp(selectedRemote.id)}
      fallbackIcon="mcp"
      details={[
        { label: "Category", value: selectedRemote.category },
        { label: "Endpoint", value: selectedRemote.url, mono: true },
        { label: "Auth", value: "Keyless OAuth 2.1 DCR" },
        { label: "Status", value: selectedConnection ? "Connected" : "Not connected" },
      ]}
      onClose={() => setMobileOpen(false)}
      footerStart={
        selectedConnection ? (
          <Button
            size="sm"
            variant="danger"
            disabled={busyKey === `remote:${selectedRemote.id}`}
            onClick={() => void handleDisconnect(selectedConnection)}
          >
            Disconnect
          </Button>
        ) : null
      }
      footerEnd={
        !selectedConnection ? (
          <Button
            size="sm"
            variant="primary"
            disabled={busyKey === `remote:${selectedRemote.id}`}
            onClick={() => void handleConnect(selectedRemote)}
          >
            {busyKey === `remote:${selectedRemote.id}` ? "Connecting…" : "Connect"}
          </Button>
        ) : null
      }
    >
      {actionError ? (
        <Text size="caption" tone="danger" role="alert">
          {actionError}
        </Text>
      ) : null}
      <Text size="caption" tone="muted" wrap>
        Official first-party HTTPS server connected through Misty's Rust host. Tokens stay strictly in your OS keyring.
      </Text>
    </HubInspector>
  ) : selectedLocal ? (
    <HubInspector
      itemKey={`local:${selectedLocal.id}`}
      title={selectedLocal.name}
      subtitle={engineLabel[selectedLocal.engine]}
      source="Local CLI MCP"
      summary={shortTarget(selectedLocal) ?? selectedLocal.transport ?? undefined}
      mark={markForEngine(selectedLocal.engine)}
      fallbackIcon="mcp"
      details={[
        { label: "Engine", value: engineLabel[selectedLocal.engine] },
        { label: "Transport", value: selectedLocal.transport ?? "—" },
        {
          label: "Target",
          value: selectedLocal.url ?? selectedLocal.command ?? "—",
          mono: true,
        },
        ...(selectedLocal.writable
          ? []
          : [
              {
                label: "Access",
                value: readonlyReasonText(selectedLocal) || "Read-only",
              },
            ]),
      ]}
      onClose={() => setMobileOpen(false)}
      footerEnd={
        <div className="flex items-center gap-2">
          <Text size="caption" tone="muted">
            {selectedLocal.enabled ? "Enabled" : "Disabled"}
          </Text>
          <Switch
            aria-label={`Toggle ${selectedLocal.name}`}
            checked={selectedLocal.enabled}
            disabled={!selectedLocal.writable || pendingId === selectedLocal.id}
            onCheckedChange={(checked) => void setEnabled(selectedLocal, checked)}
          />
        </div>
      }
    />
  ) : null;

  return (
    <>
      <HubRegistryLayout
        subHeader={
          <>
            <HubFilterChips
              ariaLabel="MCP category"
              options={categories.map((cat) => ({ value: cat, label: cat }))}
              value={category}
              onChange={setCategory}
            />
            {native && !isMobileApp() ? (
              <Button size="sm" variant="quiet" onClick={() => setSecretOpen(true)}>
                <KeyRound />
                {savedOnePasswordAccount ? "1Password" : "Add secret ref"}
              </Button>
            ) : null}
          </>
        }
        inspector={inspector}
        mobileInspectorOpen={mobileOpen}
        mobileInspectorTitle={selectedRemote?.name ?? selectedLocal?.name ?? "MCP details"}
        onMobileInspectorOpenChange={setMobileOpen}
      >
        {filteredRemote.length === 0 && filteredLocal.length === 0 ? (
          <EmptyState
            title="No matching MCP servers"
            line="Try clearing your search or picking another category."
          />
        ) : (
          <div className="flex flex-col gap-4">
            {filteredLocal.length > 0 ? (
              <HubSection title="Configured in local CLIs">
                {filteredLocal.map((entry, idx) => (
                  <HubEntryRow
                    key={`local:${entry.id}`}
                    id={`local:${entry.id}`}
                    index={idx}
                    name={entry.name}
                    summary={[engineLabel[entry.engine], shortTarget(entry)].filter(Boolean).join(" · ")}
                    source={entry.transport ?? undefined}
                    mark={markForEngine(entry.engine)}
                    fallbackIcon="mcp"
                    active={selectedKey === `local:${entry.id}`}
                    installed
                    live={entry.enabled}
                    statusLabel={entry.enabled ? "Enabled" : "Disabled"}
                    actionLabel="Manage"
                    onSelect={() => {
                      setSelectedKey(`local:${entry.id}`);
                      setMobileOpen(true);
                    }}
                    onAction={() => {
                      setSelectedKey(`local:${entry.id}`);
                      setMobileOpen(true);
                    }}
                  />
                ))}
              </HubSection>
            ) : null}

            {filteredRemote.length > 0 ? (
              <HubSection title="Remote MCP directory">
                {filteredRemote.map((entry, idx) => {
                  const connection = connectedApps.find((app) => app.url === entry.url);
                  let host = "";
                  try {
                    host = new URL(entry.url).hostname;
                  } catch {
                    host = entry.url;
                  }
                  return (
                    <HubEntryRow
                      key={`remote:${entry.id}`}
                      id={`remote:${entry.id}`}
                      index={filteredLocal.length + idx}
                      name={entry.name}
                      summary={entry.description}
                      source={entry.category}
                      meta={host}
                      mark={markForMcp(entry.id)}
                      fallbackIcon="mcp"
                      active={selectedKey === `remote:${entry.id}`}
                      installed={Boolean(connection)}
                      live={Boolean(connection)}
                      statusLabel={connection ? "Connected" : undefined}
                      actionLabel={connection ? "Manage" : "Connect"}
                      actionDisabled={busyKey === `remote:${entry.id}`}
                      onSelect={() => {
                        setSelectedKey(`remote:${entry.id}`);
                        setMobileOpen(true);
                      }}
                      onAction={() => {
                        setSelectedKey(`remote:${entry.id}`);
                        setMobileOpen(true);
                        if (!connection) void handleConnect(entry);
                      }}
                    />
                  );
                })}
              </HubSection>
            ) : null}
          </div>
        )}
      </HubRegistryLayout>

      {secretOpen ? (
        <McpSecretDialog
          inventory={inventory}
          onClose={() => setSecretOpen(false)}
          onAdded={() => {
            setSecretOpen(false);
            void reload();
          }}
        />
      ) : null}
    </>
  );
}
