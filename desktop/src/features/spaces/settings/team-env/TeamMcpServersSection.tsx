import { KeyRound, Pencil, Plus, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  IconButton,
  ListRow,
  MenuItem,
  SettingsRow,
  SettingsSection,
  Switch,
  Text,
} from "@misty-ui/desktop";
import type { SpaceTeamMcpServer } from "@features/spaces/team-environment";

export function TeamMcpServersSection({
  spaceName,
  canEdit,
  native,
  mcpServers,
  stagedMcpNames,
  busyId,
  onAdd,
  onEdit,
  onDelete,
  onToggleEnabled,
  onStage,
  onConfigureLocalKeys,
}: {
  spaceName: string;
  canEdit: boolean;
  native: boolean;
  mcpServers: SpaceTeamMcpServer[];
  stagedMcpNames: Set<string>;
  busyId: string | null;
  onAdd: () => void;
  onEdit: (server: SpaceTeamMcpServer) => void;
  onDelete: (server: SpaceTeamMcpServer) => void;
  onToggleEnabled: (server: SpaceTeamMcpServer, next: boolean) => void;
  onStage: (server: SpaceTeamMcpServer) => void;
  onConfigureLocalKeys: (server: SpaceTeamMcpServer) => void;
}) {
  return (
    <SettingsSection
      title="Team MCP servers"
      description="Shared MCP server definitions. Only non-secret metadata syncs — each member sets their own API keys, bearer tokens, and OAuth sign-ins locally on their computer."
    >
      {canEdit ? (
        <SettingsRow
          label="Add an MCP server"
          description="Declare a stdio command or remote HTTPS endpoint plus required key names (never secret values)."
        >
          <Button size="md" variant="primary" onClick={onAdd}>
            <Plus aria-hidden="true" />
            Add server
          </Button>
        </SettingsRow>
      ) : null}

      {mcpServers.length === 0 ? (
        <div className="px-2 py-2">
          <Text size="meta" tone="muted" wrap>
            No Team MCP servers are configured in {spaceName} yet.
          </Text>
        </div>
      ) : (
        mcpServers.map((server) => {
          const staged = stagedMcpNames.has(server.name.toLowerCase());
          const targetSummary =
            server.transport === "stdio"
              ? [server.command, ...server.args].filter(Boolean).join(" ")
              : server.url;
          const keyNames = [...server.env_keys, ...server.headers_keys];
          const description = [
            server.description || targetSummary,
            keyNames.length > 0 ? `Local keys: ${keyNames.join(", ")}` : undefined,
          ]
            .filter(Boolean)
            .join(" — ");
          const needsKeyConfig =
            server.env_keys.length > 0 ||
            server.headers_keys.length > 0 ||
            server.transport !== "stdio";
          return (
            <ListRow
              key={server.id}
              label={server.name}
              description={description}
              badge={
                <Badge tone={server.enabled ? "blue" : undefined} variant="secondary">
                  {server.transport}
                </Badge>
              }
              trailing={
                <>
                  {native && server.enabled ? (
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={busyId === server.id}
                      onClick={(event) => {
                        event.stopPropagation();
                        onStage(server);
                      }}
                    >
                      {staged ? "Re-stage" : "Apply"}
                    </Button>
                  ) : null}
                  {native && needsKeyConfig ? (
                    <IconButton
                      label={`Configure local keys for ${server.name}`}
                      variant="quiet"
                      onClick={(event) => {
                        event.stopPropagation();
                        onConfigureLocalKeys(server);
                      }}
                    >
                      <KeyRound />
                    </IconButton>
                  ) : null}
                  {canEdit ? (
                    <Switch
                      aria-label={`Enable ${server.name}`}
                      checked={server.enabled}
                      disabled={busyId === server.id}
                      onCheckedChange={(checked) => onToggleEnabled(server, checked === true)}
                    />
                  ) : null}
                </>
              }
              menu={
                canEdit ? (
                  <>
                    <MenuItem icon={Pencil} label="Edit server" onSelect={() => onEdit(server)} />
                    <MenuItem
                      icon={Trash2}
                      label="Delete server"
                      danger
                      onSelect={() => onDelete(server)}
                    />
                  </>
                ) : undefined
              }
            />
          );
        })
      )}
    </SettingsSection>
  );
}
