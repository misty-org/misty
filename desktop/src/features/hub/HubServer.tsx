import { useEffect, useMemo, useState } from "react";
import { RefreshCw } from "lucide-react";
import {
  Button,
  PaneLoading,
  SettingsSection,
  StateMark,
  type StateMarkKind,
} from "@misty-ui/desktop";
import { readServerStatus, type ServerStatus } from "@misty/core/account/serverInfo";
import { useCachedResource } from "@api/cache/cachedResource";
import { APIRequestError } from "@api/client/errors";
import { apiRequest } from "@api/client/request";
import { isMistyCloud, useServerChoice } from "@api/deployment/serverChoice";
import { accountAPI, serverHost, ServerSection, useAuth } from "@features/account";
import {
  ActionProgress,
  ConnectServer,
  GoogleSignInDialog,
  reachableServer,
  ServerSetup,
  setupName,
  setupPlace,
  unfinishedSetup,
  useServerActionStore,
  useServerWizardStore,
} from "@features/account/server-setup";
import { DesktopSettingsRow as Row, useSettingsSectionAction } from "@features/settings";
import { useSpacesConnection } from "@features/spaces";
import {
  SYNC_STATE_SEVERITY,
  formatSyncTimestamp,
  retrySyncItem,
  syncAllNow,
  syncKindLabel,
  syncStateLabel,
  useSyncStatusStore,
  useSyncSummary,
  type SyncItemRecord,
  type SyncItemState,
} from "@features/account/sync";
import { errorText } from "@shared/lib/format";
import { HubColumn, HubSection } from "./HubColumn";
import { ServerSshRows, ServerStatusRows, type ServerReach } from "./ServerRows";

/** Only the owner may read how the server is doing, so a refusal means somebody else owns it. */
async function readOwnStatus(): Promise<{ status: ServerStatus | null }> {
  try {
    return { status: await readServerStatus(apiRequest) };
  } catch (error) {
    if (error instanceof APIRequestError && (error.status === 403 || error.status === 404))
      return { status: null };
    throw error;
  }
}

function Refresh({ disabled, onSelect }: { disabled: boolean; onSelect: () => void }) {
  useSettingsSectionAction({ icon: RefreshCw, label: "Refresh server", disabled, onSelect });
  return null;
}

function GoogleRow({ reach, apiBase }: { reach: ServerReach; apiBase: string }) {
  const [open, setOpen] = useState(false);
  const server = useCachedResource(`server-capabilities:${apiBase}`, accountAPI.serverCapabilities);
  if (server.data?.google_sign_in !== false) return null;
  return (
    <>
      <Row
        label="Google sign-in"
        description="People sign in with an email and password. You can add Google too."
      >
        <Button variant="secondary" onClick={() => setOpen(true)}>
          Add
        </Button>
      </Row>
      {open ? (
        <GoogleSignInDialog
          address={reach.address}
          apiBase={apiBase}
          onClose={(added) => {
            setOpen(false);
            if (added) void server.reload();
          }}
        />
      ) : null}
    </>
  );
}

const MAX_SHOWN_SYNC_ITEMS = 12;

function syncStateMark(state: SyncItemState): StateMarkKind {
  switch (state) {
    case "error":
      return "failed";
    case "offline_waiting":
      return "waiting";
    case "syncing":
      return "working";
    case "synced":
      return "done";
  }
}

function ServerSyncSection() {
  const connection = useSpacesConnection((state) => state.state);
  const summary = useSyncSummary();
  const itemsMap = useSyncStatusStore((state) => state.items);
  const networkOnline = useSyncStatusStore((state) => state.networkOnline);
  const syncingAll = useSyncStatusStore((state) => state.syncingAll);
  const [retryingId, setRetryingId] = useState<string | null>(null);
  const [actionError, setActionError] = useState("");

  const effectiveState: SyncItemState =
    !networkOnline && summary.unsyncedCount > 0 && summary.state !== "error"
      ? "offline_waiting"
      : summary.state;

  const sortedItems = useMemo<SyncItemRecord[]>(() => {
    return Object.values(itemsMap)
      .sort((a, b) => {
        const diff = SYNC_STATE_SEVERITY[b.state] - SYNC_STATE_SEVERITY[a.state];
        if (diff !== 0) return diff;
        return b.updatedAt - a.updatedAt;
      })
      .slice(0, MAX_SHOWN_SYNC_ITEMS);
  }, [itemsMap]);

  let statusLabel: string;
  let statusDescription: string;
  let markKind: StateMarkKind;
  let markLabel: string;

  if (effectiveState === "error") {
    statusLabel =
      summary.errorCount === 1
        ? "1 item failed to sync"
        : `${summary.errorCount} items failed to sync`;
    statusDescription =
      "Some chats or documents could not sync. Retry below to upload your latest changes.";
    markKind = "failed";
    markLabel = "Sync failed";
  } else if (effectiveState === "offline_waiting" || !networkOnline) {
    statusLabel = summary.pendingCount > 0 ? `Offline, ${summary.pendingCount} waiting` : "Offline";
    statusDescription =
      summary.pendingCount > 0
        ? "This computer is offline. Unsynced changes stay safe here and will upload when reconnected."
        : "This computer is offline. Existing synced work remains readable here.";
    markKind = "waiting";
    markLabel = "Offline";
  } else if (connection === "reconnecting") {
    statusLabel = "Reconnecting";
    statusDescription = "Waiting for the connection to the server to return.";
    markKind = "waiting";
    markLabel = "Reconnecting";
  } else if (effectiveState === "syncing") {
    statusLabel =
      summary.pendingCount > 0
        ? `Syncing ${summary.pendingCount} ${summary.pendingCount === 1 ? "item" : "items"}`
        : "Syncing";
    statusDescription = "Uploading recent turns and document changes to Misty.";
    markKind = "working";
    markLabel = "Syncing";
  } else if (connection === "connecting") {
    statusLabel = "Connecting";
    statusDescription = "Connecting to the server.";
    markKind = "working";
    markLabel = "Connecting";
  } else {
    statusLabel = "Synced";
    statusDescription = summary.lastSyncedAt
      ? `All tracked chats and documents are up to date. ${formatSyncTimestamp(summary.lastSyncedAt)}.`
      : "All tracked chats and documents are synced across your devices.";
    markKind = "done";
    markLabel = "Synced";
  }

  const handleSyncNow = async () => {
    setActionError("");
    const result = await syncAllNow();
    if (!result.ok && result.error) setActionError(result.error);
  };

  const handleRetryOne = async (id: string) => {
    setActionError("");
    setRetryingId(id);
    try {
      const result = await retrySyncItem(id);
      if (!result.ok && result.error) setActionError(result.error);
    } finally {
      setRetryingId(null);
    }
  };

  return (
    <SettingsSection title="Sync">
      <Row
        label={statusLabel}
        description={actionError ? `${statusDescription} ${actionError}` : statusDescription}
      >
        <StateMark kind={markKind} label={markLabel} />
        <Button
          variant="secondary"
          icon={RefreshCw}
          disabled={syncingAll || !networkOnline}
          onClick={() => void handleSyncNow()}
        >
          Sync now
        </Button>
      </Row>
      {sortedItems.map((item) => {
        const itemState: SyncItemState =
          item.state === "syncing" && !networkOnline ? "offline_waiting" : item.state;
        const itemDescription = item.errorMessage
          ? `${syncKindLabel(item.kind)}, ${item.errorMessage}`
          : item.pendingCount > 0
            ? `${syncKindLabel(item.kind)}, ${syncStateLabel(itemState)} (${item.pendingCount})`
            : `${syncKindLabel(item.kind)}, ${formatSyncTimestamp(item.lastSyncedAt)}`;
        return (
          <Row key={item.id} label={item.title} description={itemDescription}>
            <StateMark kind={syncStateMark(itemState)} label={syncStateLabel(itemState)} />
            {itemState === "error" ? (
              <Button
                variant="secondary"
                disabled={syncingAll || retryingId === item.id || !networkOnline}
                onClick={() => void handleRetryOne(item.id)}
              >
                Retry
              </Button>
            ) : null}
          </Row>
        );
      })}
    </SettingsSection>
  );
}

/** The server this app is on, and the way to one of your own. */
export function HubServer({ at, inDialog }: { at?: "server"; inDialog?: boolean }) {
  const { user } = useAuth();
  const choice = useServerChoice((state) => state.choice);
  const { info, load } = useServerWizardStore();
  const [settingUp, setSettingUp] = useState(false);
  useEffect(() => void load(), [load]);

  const cloud = isMistyCloud(choice);
  const apiBase = choice?.mode === "server" ? choice.url : "";
  const hostname = serverHost(apiBase);
  const own = useCachedResource(
    user && apiBase ? `server-status:${apiBase}:${user.id}` : null,
    readOwnStatus,
  );
  const status = own.data?.status;
  const saved = info?.saved ?? [];
  const reached = reachableServer(saved, hostname);
  const reach = reached && { address: reached.address, onChanged: () => void own.reload() };
  const run = useServerActionStore((state) => (reached ? state.runs[reached.address] : undefined));
  const left = unfinishedSetup(saved);

  if (settingUp)
    return (
      <div className="min-h-0 flex-1">
        <ServerSetup
          onLeave={() => setSettingUp(false)}
          onOwned={() => {
            setSettingUp(false);
            void own.reload();
          }}
        />
      </div>
    );

  const down = Boolean(own.error);
  return (
    <HubColumn at={at} inDialog={inDialog}>
      <HubSection id="server" title="This server">
        {user ? <Refresh disabled={own.refreshing} onSelect={() => void own.reload()} /> : null}
        <ServerSection />
        {own.loading ? <PaneLoading row label="Checking the server" /> : null}
        {down ? (
          <Row label="The server didn’t answer" description={errorText(own.error)}>
            {null}
          </Row>
        ) : null}
        {down && reach ? (
          <ServerSshRows reach={reach} />
        ) : status ? (
          <ServerStatusRows status={status} reach={reach} />
        ) : own.data && !down ? (
          <Row
            label="Updates and backups"
            description={cloud ? "Misty looks after them." : "The server’s owner looks after them."}
          >
            {null}
          </Row>
        ) : null}
        {status && reach && !down ? <GoogleRow reach={reach} apiBase={apiBase} /> : null}
        {info && status && !reach && !cloud ? <ConnectServer hostname={hostname} /> : null}
      </HubSection>
      {user ? <ServerSyncSection /> : null}
      {run && run.action !== "install" ? <ActionProgress run={run} /> : null}
      {left || (own.data && !status) ? (
        <SettingsSection title="Your own server">
          <Row
            label={left ? `Go on with ${setupName(left)}` : "Set up a server"}
            description={
              left
                ? setupPlace(left)
                : "Keep your Spaces, messages and files on a server you rent. Misty takes you through it."
            }
          >
            <Button variant="secondary" onClick={() => setSettingUp(true)}>
              {left ? "Continue" : "Set up"}
            </Button>
          </Row>
        </SettingsSection>
      ) : null}
    </HubColumn>
  );
}
