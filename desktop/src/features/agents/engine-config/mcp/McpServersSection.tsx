import { useState } from "react";
import { Plus, RefreshCw } from "lucide-react";
import { DesktopSettingsRow as Row } from "@features/settings";
import { directAppsAPI } from "@api/directApps";
import { hasTauriInternals } from "@shared/platform/tauri";
import { openExternalLink } from "@shared/platform/openExternalLink";
import {
  Button,
  ConfirmDeleteDialog,
  ErrorState,
  PaneLoading,
  notify,
  useNotice,
} from "@misty-ui/desktop";
import { errorMessageOf } from "./errorMessage";
import type { McpDeleteTarget } from "./types";
import { useMcpInventory } from "./useMcpInventory";
import { useMcpProbes } from "./useMcpProbes";
import { McpCliServerRow } from "./McpCliServerRow";
import { McpManagedServerRow } from "./McpManagedServerRow";
import { McpSecretDialog } from "./McpSecretDialog";
import { McpServerFormDialog } from "./McpServerFormDialog";
import {
  setOnePasswordAccount,
  useOnePasswordAccount,
} from "@features/agents/engine-config/onepasswordAccount";

export function McpServersSection({
  addOpenExternal,
  onAddOpenExternalChange,
}: {
  addOpenExternal?: boolean;
  onAddOpenExternalChange?: (open: boolean) => void;
} = {}) {
  const [secret, setSecret] = useState(false);
  const [internalAddOpen, setInternalAddOpen] = useState(false);
  const [editEntryId, setEditEntryId] = useState<string | null>(null);
  const [checkingAll, setCheckingAll] = useState(false);
  const [pendingDelete, setPendingDelete] = useState<McpDeleteTarget | null>(null);

  const addOpen = addOpenExternal ?? internalAddOpen;
  const setAddOpen = (open: boolean) => {
    setInternalAddOpen(open);
    onAddOpenExternalChange?.(open);
  };

  const native = hasTauriInternals();
  const {
    inventory,
    managedServers,
    disabledToolsByServer,
    loading,
    error,
    reload,
    setEnabled,
    setManagedEnabled,
    saveServer,
    deleteServer,
    setToolEnabled,
    pendingId,
  } = useMcpInventory();
  const errorMessage = error
    ? errorMessageOf(error, "Check your CLI configuration and try again.")
    : "";
  useNotice(Boolean(errorMessage && inventory), { message: errorMessage, tone: "error" });
  const savedOnePasswordAccount = useOnePasswordAccount();
  const probes = useMcpProbes();
  const { runProbe } = probes;

  if (!native) return null;
  if (loading && !inventory) return <PaneLoading label="MCP servers" inline />;
  if (errorMessage && !inventory) {
    return (
      <ErrorState
        inline
        title="MCP servers couldn't load"
        line={errorMessage}
        action={{ label: "Try again", variant: "secondary", onClick: () => void reload() }}
      />
    );
  }

  const cliEntries = (inventory?.engines ?? []).flatMap((engine) => engine.config.entries);
  const hasAnyServers = managedServers.length > 0 || cliEntries.length > 0;

  const handleCheckAll = async () => {
    setCheckingAll(true);
    try {
      const jobs: Promise<void>[] = [];
      for (const server of managedServers) {
        if (server.enabled) jobs.push(runProbe(server.entryId));
      }
      for (const entry of cliEntries) {
        if (entry.enabled) {
          jobs.push(runProbe(entry.id));
        }
      }
      await Promise.allSettled(jobs);
    } finally {
      setCheckingAll(false);
    }
  };

  const handleOAuthTrigger = async (url: string, name: string) => {
    try {
      const started = await directAppsAPI.connect(url, name);
      await openExternalLink(started.url);
      notify({ message: `Opened sign-in for ${name} in your browser.` });
    } catch (cause) {
      notify({
        tone: "error",
        message: errorMessageOf(cause, `Couldn't start OAuth sign-in for ${name}.`),
      });
    }
  };

  return (
    <>
      <Row
        label="MCP servers"
        description="Add a remote HTTP/SSE or local stdio server, inspect live status, and toggle individual tools."
      >
        {hasAnyServers ? (
          <Button
            variant="quiet"
            icon={RefreshCw}
            disabled={checkingAll}
            onClick={() => void handleCheckAll()}
          >
            Check all
          </Button>
        ) : null}
        <Button variant="primary" icon={Plus} onClick={() => setAddOpen(true)}>
          Add server
        </Button>
      </Row>

      <Row
        label="1Password references"
        description={
          savedOnePasswordAccount
            ? `Saved 1Password account: ${savedOnePasswordAccount}`
            : "Check a vault reference or use one with a new local MCP server."
        }
      >
        {savedOnePasswordAccount ? (
          <Button variant="quiet" size="sm" onClick={() => setOnePasswordAccount(null)}>
            Clear saved account
          </Button>
        ) : null}
        <Button variant="quiet" onClick={() => setSecret(true)}>
          Set up 1Password
        </Button>
      </Row>

      {!hasAnyServers ? (
        <Row
          label="No MCP servers configured"
          description="Click Add server above, or configure a server in your engine's own config file."
        >
          {null}
        </Row>
      ) : null}

      {managedServers.map((server) => (
        <McpManagedServerRow
          key={server.entryId}
          server={server}
          probes={probes}
          disabledTools={disabledToolsByServer[server.entryId] ?? server.disabledTools}
          pending={pendingId === server.entryId}
          onSignIn={(url, name) => void handleOAuthTrigger(url, name)}
          onEdit={setEditEntryId}
          onRemove={setPendingDelete}
          onSetEnabled={(enabled) => void setManagedEnabled(server, enabled).catch(() => undefined)}
          onSetToolsEnabled={setToolEnabled}
        />
      ))}

      {cliEntries.map((entry) => (
        <McpCliServerRow
          key={entry.id}
          entry={entry}
          probes={probes}
          disabledTools={disabledToolsByServer[entry.id] ?? []}
          pending={pendingId === entry.id}
          onProbe={() => void runProbe(entry.id)}
          onSignIn={(url, name) => void handleOAuthTrigger(url, name)}
          onEdit={setEditEntryId}
          onRemove={setPendingDelete}
          onSetEnabled={(enabled) => void setEnabled(entry, enabled).catch(() => undefined)}
          onSetToolsEnabled={setToolEnabled}
        />
      ))}

      {secret ? (
        <McpSecretDialog
          inventory={inventory}
          onClose={() => setSecret(false)}
          onAdded={() => {
            setSecret(false);
            void reload().catch(() => undefined);
          }}
        />
      ) : null}

      {addOpen || editEntryId ? (
        <McpServerFormDialog
          editEntryId={editEntryId}
          onClose={() => {
            setAddOpen(false);
            setEditEntryId(null);
          }}
          onSave={async (request) => {
            const saved = await saveServer(request);
            const targetId = saved?.entryId ?? request.entryId ?? null;
            if (targetId) {
              probes.expand(targetId);
              void runProbe(targetId);
            }
          }}
          onDelete={async (request) => {
            await deleteServer(request);
            probes.forget(request.entryId);
          }}
        />
      ) : null}

      <ConfirmDeleteDialog
        open={pendingDelete !== null}
        onOpenChange={(open) => {
          if (!open) setPendingDelete(null);
        }}
        title={`Remove "${pendingDelete?.name ?? ""}"?`}
        what="This removes the MCP server configuration and its per-tool settings from this computer."
        confirmLabel="Remove"
        onConfirm={async () => {
          if (!pendingDelete) return;
          const target = pendingDelete;
          await deleteServer(target);
          probes.forget(target.entryId);
          notify({ message: `Removed MCP server ${target.name}.` });
        }}
      />

    </>
  );
}
