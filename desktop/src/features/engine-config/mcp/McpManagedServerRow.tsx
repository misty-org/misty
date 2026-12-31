import { ChevronDown, ChevronRight, LogIn, Pencil, RefreshCw, Trash2 } from "lucide-react";
import { Badge, IconButton, MenuItem, RowTools } from "@misty-ui/desktop";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { SwitchControl } from "@/features/settings/SettingsControls";
import { managedServerSummary } from "./mcpServerSummary";
import { McpServerToolsPanel } from "./McpServerToolsPanel";
import { McpStatusBadge } from "./McpStatusBadge";
import type { McpDeleteTarget, McpManagedServer, McpSetToolEnabledRequest } from "./types";
import type { McpProbes } from "./useMcpProbes";

/** A server added in Misty, with its tools under it when opened. */
export function McpManagedServerRow({
  server,
  probes,
  disabledTools: disabled,
  pending,
  onSignIn,
  onEdit,
  onRemove,
  onSetEnabled,
  onSetToolsEnabled,
}: {
  server: McpManagedServer;
  probes: McpProbes;
  disabledTools: readonly string[];
  /** A change to the server is on its way. */
  pending: boolean;
  onSignIn: (url: string, name: string) => void;
  onEdit: (entryId: string) => void;
  onRemove: (target: McpDeleteTarget) => void;
  onSetEnabled: (enabled: boolean) => void;
  onSetToolsEnabled: (request: McpSetToolEnabledRequest) => Promise<unknown>;
}) {
  const key = server.entryId;
  const { result, probing, expanded } = probes.stateOf(key);
  const canSignIn =
    server.transport !== "stdio" &&
    Boolean(server.url?.startsWith("https://")) &&
    (server.authMode === "oauth" || result?.status === "needs_auth");
  return (
    <div key={key} className="grid">
      <Row
        label={server.name}
        description={managedServerSummary(server)}
        menu={
          <>
            <MenuItem
              icon={RefreshCw}
              label="Check connection"
              onSelect={() => {
                probes.expand(key);
                void probes.runProbe(key);
              }}
            />
            {canSignIn && server.url ? (
              <MenuItem
                icon={LogIn}
                label="Sign in"
                onSelect={() => onSignIn(server.url!, server.name)}
              />
            ) : null}
            <MenuItem icon={Pencil} label="Edit" onSelect={() => onEdit(key)} />
            <MenuItem
              icon={Trash2}
              label="Remove"
              danger
              onSelect={() => onRemove({ entryId: key, name: server.name })}
            />
          </>
        }
      >
        <McpStatusBadge result={result} probing={probing} />
        {disabled.length > 0 ? <Badge tone="amber">{`${disabled.length} off`}</Badge> : null}
        <RowTools reveal="always">
          <IconButton
            label={expanded ? `Hide tools for ${server.name}` : `Show tools for ${server.name}`}
            onClick={() =>
              probes.toggleExpanded(key, () => {
                void probes.runProbe(key);
              })
            }
          >
            {expanded ? <ChevronDown /> : <ChevronRight />}
          </IconButton>
          <IconButton
            label={`Check ${server.name}`}
            disabled={probing}
            onClick={() => {
              probes.expand(key);
              void probes.runProbe(key);
            }}
          >
            <RefreshCw />
          </IconButton>
          <IconButton label={`Edit ${server.name}`} onClick={() => onEdit(key)}>
            <Pencil />
          </IconButton>
        </RowTools>
        <SwitchControl
          checked={server.enabled}
          disabled={pending}
          onChange={(enabled) => onSetEnabled(enabled)}
        />
      </Row>
      {expanded ? (
        <McpServerToolsPanel
          serverKey={key}
          serverName={server.name}
          remoteUrl={server.url}
          result={result ?? null}
          probing={probing}
          disabledTools={disabled}
          onProbe={() => void probes.runProbe(key)}
          onSetToolsEnabled={async (toolNames, enabled) => {
            await onSetToolsEnabled({
              serverKey: key,
              serverName: server.name,
              toolNames,
              enabled,
            });
          }}
        />
      ) : null}
    </div>
  );
}
