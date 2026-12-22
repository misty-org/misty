import { useEffect, useMemo, useState } from "react";
import {
  Button,
  Checkbox,
  EmptyState,
  HubEntryRow,
  HubFilterChips,
  HubInspector,
  HubRegistryLayout,
  HubSection,
  Input,
  Text,
  notify,
} from "@misty/ui";
import { OAuthBrokerConnect } from "@/features/plugins/OAuthBrokerConnect";
import { LocalBridgesPanel } from "@/features/plugins/LocalBridgesPanel";
import {
  GOOGLE_WORKSPACE_SCOPE_GROUPS,
  buildGoogleWorkspaceScope,
  disconnectByoProvider,
  getByoProviderStatus,
  getOAuthProviderStatus,
  setByoProviderToken,
  type ByoConnectorProviderId,
  type GoogleWorkspaceScopeGroupId,
  type OAuthBrokerProviderId,
} from "@/features/plugins/oauth_broker_client";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { markForConnector } from "./brand_helpers";

type ConnectorFilter = "all" | "oauth" | "byo" | "local";

type ConnectorEntry =
  | {
      id: OAuthBrokerProviderId;
      kind: "oauth";
      name: string;
      summary: string;
      meta: string;
      source: string;
    }
  | {
      id: Exclude<ByoConnectorProviderId, "twilio">;
      kind: "byo";
      name: string;
      summary: string;
      meta: string;
      source: string;
      placeholder: string;
    }
  | {
      id: "local-bridges";
      kind: "local";
      name: string;
      summary: string;
      meta: string;
      source: string;
    };

const OPTIONAL_GOOGLE_GROUPS: GoogleWorkspaceScopeGroupId[] = [
  "gmail_readonly",
  "gmail_compose",
  "calendar",
  "drive_readonly",
];

export const CONNECTOR_ENTRIES: readonly ConnectorEntry[] = [
  {
    id: "slack",
    kind: "oauth",
    name: "Slack",
    summary: "Receive sanitized agent summaries and approve actions in Slack channels.",
    meta: "OS keyring",
    source: "OAuth",
  },
  {
    id: "discord",
    kind: "oauth",
    name: "Discord",
    summary: "Bridge Misty agent status updates and approvals into Discord servers.",
    meta: "OS keyring",
    source: "OAuth",
  },
  {
    id: "lark",
    kind: "oauth",
    name: "Lark",
    summary: "Connect Lark bot webhooks and approvals to your local Misty host.",
    meta: "OS keyring",
    source: "OAuth",
  },
  {
    id: "google",
    kind: "oauth",
    name: "Google Workspace",
    summary: "Least-privilege OAuth scopes for Gmail, Calendar, and Drive.",
    meta: "4 optional scopes",
    source: "OAuth",
  },
  {
    id: "telegram",
    kind: "byo",
    name: "Telegram",
    summary: "Run private Telegram bot sessions backed by your local Misty host.",
    meta: "BotFather token",
    source: "BYO",
    placeholder: "Paste BotFather token",
  },
  {
    id: "whatsapp",
    kind: "byo",
    name: "WhatsApp",
    summary: "Receive summaries and approvals from agents on WhatsApp Cloud API.",
    meta: "Cloud API token",
    source: "BYO",
    placeholder: "Paste WhatsApp Cloud API token",
  },
  {
    id: "teams",
    kind: "byo",
    name: "Microsoft Teams",
    summary: "Bring Misty agents into Teams channels with Bot Framework credentials.",
    meta: "Bot Framework",
    source: "BYO",
    placeholder: "Paste Teams Bot Framework secret",
  },
  {
    id: "local-bridges",
    kind: "local",
    name: "Local bridges",
    summary: "Opt-in macOS iMessage bridge and BYO Twilio SMS/voice credentials.",
    meta: "Local device",
    source: "Bridge",
  },
];

const FILTER_OPTIONS: readonly { value: ConnectorFilter; label: string }[] = [
  { value: "all", label: "All" },
  { value: "oauth", label: "OAuth" },
  { value: "byo", label: "BYO token" },
  { value: "local", label: "Local bridges" },
];

export function useConnectorStatuses(refreshToken = 0) {
  const desktop = hasTauriInternals();
  const [connected, setConnected] = useState<Record<string, boolean>>({});

  useEffect(() => {
    if (!desktop) return;
    let active = true;
    const oauthIds: OAuthBrokerProviderId[] = ["slack", "discord", "lark", "google"];
    const byoIds: Exclude<ByoConnectorProviderId, "twilio">[] = ["telegram", "whatsapp", "teams"];
    void Promise.all([
      ...oauthIds.map(async (id) => {
        const status = await getOAuthProviderStatus(id).catch(() => null);
        return [id, Boolean(status?.connected)] as const;
      }),
      ...byoIds.map(async (id) => {
        const status = await getByoProviderStatus(id).catch(() => null);
        return [id, Boolean(status?.connected)] as const;
      }),
    ]).then((rows) => {
      if (!active) return;
      const next: Record<string, boolean> = {};
      for (const [id, isOn] of rows) next[id] = isOn;
      setConnected(next);
    });
    return () => {
      active = false;
    };
  }, [desktop, refreshToken]);

  return { connected, setConnected };
}

function ByoInspectorForm({
  provider,
  name,
  placeholder,
  stored,
  onChanged,
}: {
  provider: Exclude<ByoConnectorProviderId, "twilio">;
  name: string;
  placeholder: string;
  stored: boolean;
  onChanged: (connected: boolean) => void;
}) {
  const [token, setToken] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    setToken("");
    setError("");
  }, [provider]);

  const handleSave = async () => {
    const trimmed = token.trim();
    if (!trimmed) return;
    setBusy(true);
    setError("");
    try {
      const status = await setByoProviderToken(provider, trimmed);
      const isOn = Boolean(status?.connected);
      onChanged(isOn);
      setToken("");
      notify({ message: `Saved ${name} bot token in your OS keyring.` });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : `Could not save ${name} token.`);
    } finally {
      setBusy(false);
    }
  };

  const handleDisconnect = async () => {
    setBusy(true);
    setError("");
    try {
      await disconnectByoProvider(provider);
      onChanged(false);
      notify({ message: `Removed ${name} bot token from your OS keyring.` });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : `Could not remove ${name} token.`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex flex-col gap-2.5">
      <Text size="caption" weight="medium" tone="bright">
        Bot credential
      </Text>
      <Input
        type="password"
        aria-label={`${name} bot token`}
        placeholder={placeholder}
        value={token}
        onChange={(e) => setToken(e.target.value)}
        disabled={busy}
      />
      {error ? (
        <Text size="caption" tone="danger" role="alert">
          {error}
        </Text>
      ) : null}
      <div className="flex items-center justify-between gap-2 pt-1">
        <div>
          {stored ? (
            <Button size="sm" variant="danger" disabled={busy} onClick={() => void handleDisconnect()}>
              Disconnect
            </Button>
          ) : null}
        </div>
        <Button
          size="sm"
          variant="primary"
          disabled={busy || !token.trim()}
          onClick={() => void handleSave()}
        >
          Save token
        </Button>
      </div>
    </div>
  );
}

export function HubConnectorsView({
  query,
  refreshToken,
  initialSelectedId,
}: {
  query: string;
  refreshToken: number;
  initialSelectedId?: string | null;
}) {
  const [filter, setFilter] = useState<ConnectorFilter>("all");
  const [selectedId, setSelectedId] = useState<string>(initialSelectedId ?? "slack");
  const [mobileOpen, setMobileOpen] = useState(false);
  const [selectedGoogleGroups, setSelectedGoogleGroups] = useState<GoogleWorkspaceScopeGroupId[]>([
    "profile",
  ]);
  const { connected, setConnected } = useConnectorStatuses(refreshToken);

  useEffect(() => {
    if (initialSelectedId) {
      setSelectedId(initialSelectedId);
      setMobileOpen(true);
    }
  }, [initialSelectedId]);

  const googleScope = useMemo(
    () => buildGoogleWorkspaceScope(selectedGoogleGroups),
    [selectedGoogleGroups],
  );

  const toggleGoogleGroup = (id: GoogleWorkspaceScopeGroupId, checked: boolean) => {
    setSelectedGoogleGroups((prev) => {
      if (checked) return prev.includes(id) ? prev : [...prev, id];
      return prev.filter((item) => item !== id);
    });
  };

  const q = query.trim().toLowerCase();
  const visible = CONNECTOR_ENTRIES.filter((entry) => {
    if (filter !== "all" && entry.kind !== filter) return false;
    if (!q) return true;
    return `${entry.name} ${entry.summary} ${entry.source}`.toLowerCase().includes(q);
  });

  const selected = CONNECTOR_ENTRIES.find((item) => item.id === selectedId) ?? visible[0];

  const renderEntry = (entry: ConnectorEntry, index: number) => {
    const isOn = Boolean(connected[entry.id]);
    return (
      <HubEntryRow
        key={entry.id}
        id={entry.id}
        index={index}
        name={entry.name}
        summary={entry.summary}
        source={entry.source}
        meta={entry.meta}
        mark={entry.id === "local-bridges" ? undefined : markForConnector(entry.id)}
        fallbackIcon={entry.id === "local-bridges" ? "terminal" : "connector"}
        active={selected?.id === entry.id}
        installed={isOn}
        live={isOn}
        statusLabel={isOn ? "Connected" : undefined}
        actionLabel={isOn ? "Manage" : entry.kind === "local" ? "Open" : "Connect"}
        onSelect={() => {
          setSelectedId(entry.id);
          setMobileOpen(true);
        }}
        onAction={() => {
          setSelectedId(entry.id);
          setMobileOpen(true);
        }}
      />
    );
  };

  const oauthRows = visible.filter((e) => e.kind === "oauth");
  const byoRows = visible.filter((e) => e.kind === "byo");
  const localRows = visible.filter((e) => e.kind === "local");

  const inspector = selected ? (
    <HubInspector
      itemKey={selected.id}
      title={selected.name}
      subtitle={selected.kind === "local" ? "Device bridges" : "OS keyring storage"}
      source={selected.source}
      summary={selected.summary}
      mark={selected.id === "local-bridges" ? undefined : markForConnector(selected.id)}
      fallbackIcon={selected.id === "local-bridges" ? "terminal" : "connector"}
      details={
        selected.kind === "local"
          ? undefined
          : [
              { label: "Provider", value: selected.id, mono: true },
              { label: "Credentials", value: "OS keyring only" },
              { label: "Status", value: connected[selected.id] ? "Connected" : "Not connected" },
            ]
      }
      onClose={() => setMobileOpen(false)}
    >
      {selected.kind === "oauth" ? (
        <div className="flex flex-col gap-3">
          <OAuthBrokerConnect
            provider={selected.id}
            scope={selected.id === "google" ? googleScope : undefined}
            deferLoad
            onConnected={() => setConnected((prev) => ({ ...prev, [selected.id]: true }))}
            onDisconnected={() => setConnected((prev) => ({ ...prev, [selected.id]: false }))}
          />
          {selected.id === "google" ? (
            <div className="flex flex-col gap-2 border-t border-charcoal-border pt-3">
              <Text size="caption" weight="medium" tone="bright">
                Optional scopes
              </Text>
              {OPTIONAL_GOOGLE_GROUPS.map((groupId) => {
                const info = GOOGLE_WORKSPACE_SCOPE_GROUPS[groupId];
                const checked = selectedGoogleGroups.includes(groupId);
                return (
                  <label
                    key={groupId}
                    className="flex cursor-pointer items-start gap-2 rounded-md border border-charcoal-border bg-charcoal-bg px-2.5 py-2"
                  >
                    <Checkbox
                      aria-label={info.label}
                      checked={checked}
                      onCheckedChange={(val) => toggleGoogleGroup(groupId, val === true)}
                    />
                    <div className="flex min-w-0 flex-col">
                      <Text size="caption" weight="medium">
                        {info.label}
                      </Text>
                      <Text size="caption" tone="muted" wrap>
                        {info.description}
                      </Text>
                    </div>
                  </label>
                );
              })}
            </div>
          ) : null}
        </div>
      ) : selected.kind === "byo" ? (
        <ByoInspectorForm
          provider={selected.id}
          name={selected.name}
          placeholder={selected.placeholder}
          stored={Boolean(connected[selected.id])}
          onChanged={(isOn) => setConnected((prev) => ({ ...prev, [selected.id]: isOn }))}
        />
      ) : (
        <div className="flex flex-col gap-2">
          <LocalBridgesPanel />
        </div>
      )}
    </HubInspector>
  ) : null;

  return (
    <HubRegistryLayout
      subHeader={
        <HubFilterChips
          ariaLabel="Connector type"
          options={FILTER_OPTIONS}
          value={filter}
          onChange={setFilter}
        />
      }
      inspector={inspector}
      mobileInspectorOpen={mobileOpen}
      mobileInspectorTitle={selected?.name ?? "Connector details"}
      onMobileInspectorOpenChange={setMobileOpen}
    >
      {visible.length === 0 ? (
        <EmptyState
          title="No matching connectors"
          line="Try clearing your search or choosing a different filter."
        />
      ) : filter === "all" && !q ? (
        <div className="flex flex-col gap-4">
          {oauthRows.length > 0 ? (
            <HubSection title="OAuth messaging & apps">
              {oauthRows.map((entry, idx) => renderEntry(entry, idx))}
            </HubSection>
          ) : null}
          {byoRows.length > 0 ? (
            <HubSection title="BYO bot tokens">
              {byoRows.map((entry, idx) => renderEntry(entry, oauthRows.length + idx))}
            </HubSection>
          ) : null}
          {localRows.length > 0 ? (
            <HubSection title="Local bridges">
              {localRows.map((entry, idx) =>
                renderEntry(entry, oauthRows.length + byoRows.length + idx),
              )}
            </HubSection>
          ) : null}
        </div>
      ) : (
        visible.map((entry, idx) => renderEntry(entry, idx))
      )}
    </HubRegistryLayout>
  );
}
