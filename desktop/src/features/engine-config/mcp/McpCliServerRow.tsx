import {
  ChevronDown,
  ChevronRight,
  FolderOpen,
  LogIn,
  Pencil,
  RefreshCw,
  Trash2,
} from "lucide-react";
import { Badge, IconButton, MenuItem, RowTools } from "@misty-ui/desktop";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { SwitchControl } from "@/features/settings/SettingsControls";
import { mcpAPI } from "./api";
import { copy } from "./copy";
import { cliEntrySummary } from "./mcpServerSummary";
import { McpServerToolsPanel } from "./McpServerToolsPanel";
import { McpStatusBadge } from "./McpStatusBadge";
import type { McpConfigEntry, McpDeleteTarget, McpSetToolEnabledRequest } from "./types";
import type { McpProbes } from "./useMcpProbes";

/** A server from an engine's own config file, with its tools under it when opened. */
export function McpCliServerRow({
  entry,
  probes,
  disabledTools: disabled,
  pending,
  onProbe,
  onSignIn,
  onEdit,
  onRemove,
  onSetEnabled,
  onSetToolsEnabled,
}: {
  entry: McpConfigEntry;
  probes: McpProbes;
  disabledTools: readonly string[];
  /** A change to the server is on its way. */
  pending: boolean;
  /** Checks it, asking first when its file came with a project. */
  onProbe: () => void;
  onSignIn: (url: string, name: string) => void;
  onEdit: (entryId: string) => void;
  onRemove: (target: McpDeleteTarget) => void;
  onSetEnabled: (enabled: boolean) => void;
  onSetToolsEnabled: (request: McpSetToolEnabledRequest) => Promise<unknown>;
}) {
  const key = entry.id;
  const { result, probing, expanded } = probes.stateOf(key);
  const canEditCli =
    entry.source === "claude_user" || entry.source === "codex_user" || entry.source === "grok_user";
  const canSignIn = Boolean(entry.url?.startsWith("https://")) && result?.status === "needs_auth";
  return (
    <div key={key} className="grid">
      <Row
        label={entry.name}
        description={cliEntrySummary(entry)}
        menu={
          <>
            <MenuItem
              icon={RefreshCw}
              label="Check connection"
              onSelect={() => {
                probes.expand(key);
                onProbe();
              }}
            />
            {canSignIn && entry.url ? (
              <MenuItem
                icon={LogIn}
                label="Sign in"
                onSelect={() => onSignIn(entry.url!, entry.name)}
              />
            ) : null}
            {canEditCli ? (
              <MenuItem icon={Pencil} label="Edit" onSelect={() => onEdit(key)} />
            ) : null}
            <MenuItem
              icon={FolderOpen}
              label={copy.reveal}
              onSelect={() => void mcpAPI.reveal(entry.path, null).catch(() => undefined)}
            />
            {canEditCli ? (
              <MenuItem
                icon={Trash2}
                label="Remove"
                danger
                onSelect={() =>
                  onRemove({
                    entryId: key,
                    name: entry.name,
                    engine: entry.engine,
                  })
                }
              />
            ) : null}
          </>
        }
      >
        <McpStatusBadge result={result} probing={probing} />
        {disabled.length > 0 ? <Badge tone="amber">{`${disabled.length} off`}</Badge> : null}
        <RowTools reveal="always">
          <IconButton
            label={expanded ? `Hide tools for ${entry.name}` : `Show tools for ${entry.name}`}
            onClick={() =>
              probes.toggleExpanded(key, () => {
                if (!entry.workspaceFile) void probes.runProbe(key);
              })
            }
          >
            {expanded ? <ChevronDown /> : <ChevronRight />}
          </IconButton>
          <IconButton
            label={`Check ${entry.name}`}
            disabled={probing}
            onClick={() => {
              probes.expand(key);
              onProbe();
            }}
          >
            <RefreshCw />
          </IconButton>
          {canEditCli ? (
            <IconButton label={`Edit ${entry.name}`} onClick={() => onEdit(key)}>
              <Pencil />
            </IconButton>
          ) : null}
        </RowTools>
        <SwitchControl
          checked={entry.enabled}
          disabled={!entry.writable || pending}
          onChange={(enabled) => onSetEnabled(enabled)}
        />
      </Row>
      {expanded ? (
        <McpServerToolsPanel
          serverKey={key}
          serverName={entry.name}
          engine={entry.engine}
          remoteUrl={entry.url}
          result={result ?? null}
          probing={probing}
          disabledTools={disabled}
          onProbe={() => onProbe()}
          onSetToolsEnabled={async (toolNames, enabled) => {
            await onSetToolsEnabled({
              serverKey: key,
              serverName: entry.name,
              engine: entry.engine,
              toolNames,
              enabled,
            });
          }}
        />
      ) : null}
    </div>
  );
}
