import { useEffect, useState } from "react";
import {
  EmptyState,
  HubEntryRow,
  HubRegistryLayout,
  HubSection,
  Text,
  type DiscoveredSkill,
  type PluginCardEntry,
} from "@misty/ui";
import { OFFERED_ENGINES, type EngineId } from "@/features/engine-config/channels";
import {
  skillsAndProjectAPI,
  type SharedSkillEntry,
} from "@/features/agents/tools/skills_and_project_api";
import { catalogRows } from "@/features/agents/skills/SkillsPage";
import { engineLabel } from "@/features/engine-config/mcp/secret_reference";
import { useMcpInventory } from "@/features/engine-config/mcp/use_mcp_inventory";
import { OFFICIAL_REMOTE_MCP_DIRECTORY } from "@/features/plugins/mcp_directory";
import type { DirectAppConnection } from "@/features/plugins/use_unified_extensions";
import { CONNECTOR_ENTRIES, useConnectorStatuses } from "./HubConnectorsView";
import {
  markForConnector,
  markForEngine,
  markForExtension,
  markForMcp,
} from "./brand_helpers";

export type InstalledJumpTarget = {
  tab: "extensions" | "connectors" | "skills" | "mcp";
  selectedId: string;
};

/**
 * Combined global Installed view across Extensions, Connectors, Skills, and MCP.
 * Opened from the Installed icon button beside Search on the Hub toolbar.
 */
export function HubInstalledView({
  query,
  refreshToken,
  extensions,
  connectedApps,
  onOpen,
}: {
  query: string;
  refreshToken: number;
  extensions: readonly PluginCardEntry[];
  connectedApps: readonly DirectAppConnection[];
  onOpen: (target: InstalledJumpTarget) => void;
}) {
  const { connected: connectorStatus } = useConnectorStatuses(refreshToken);
  const { inventory } = useMcpInventory(null);
  const [skills, setSkills] = useState<DiscoveredSkill[]>([]);

  useEffect(() => {
    let active = true;
    void Promise.allSettled(
      OFFERED_ENGINES.map(async (engine) => ({
        engine,
        skills: await skillsAndProjectAPI.discoverEngineSkills(engine, ""),
      })),
    ).then((results) => {
      if (!active) return;
      setSkills(
        catalogRows(
          results.flatMap((result) =>
            result.status === "fulfilled"
              ? [result.value as { engine: EngineId; skills: SharedSkillEntry[] }]
              : [],
          ),
        ),
      );
    });
    return () => {
      active = false;
    };
  }, [refreshToken]);

  const q = query.trim().toLowerCase();
  const match = (haystack: string) => !q || haystack.toLowerCase().includes(q);

  const installedExtensions = extensions.filter(
    (entry) =>
      entry.enabled !== undefined &&
      match(`${entry.name} ${entry.description ?? ""} ${entry.source}`),
  );

  const connectedConnectors = CONNECTOR_ENTRIES.filter(
    (entry) =>
      Boolean(connectorStatus[entry.id]) &&
      match(`${entry.name} ${entry.summary} ${entry.source}`),
  );

  const discoveredSkills = skills.filter((skill) =>
    match(`${skill.name} ${skill.description ?? ""} ${skill.providers.map((p) => p.label).join(" ")}`),
  );

  const localMcps = (inventory?.engines ?? [])
    .flatMap((engine) => engine.config.entries)
    .filter((entry) => match(`${entry.name} ${engineLabel[entry.engine]}`));

  const remoteMcps = OFFICIAL_REMOTE_MCP_DIRECTORY.filter((entry) => {
    const conn = connectedApps.find((app) => app.url === entry.url);
    return Boolean(conn) && match(`${entry.name} ${entry.description} ${entry.category}`);
  });

  const totalCount =
    installedExtensions.length +
    connectedConnectors.length +
    discoveredSkills.length +
    localMcps.length +
    remoteMcps.length;

  let index = 0;

  return (
    <HubRegistryLayout
      subHeader={
        <div className="flex items-baseline gap-2">
          <Text as="h2" size="body" weight="semibold" tone="bright">
            Installed
          </Text>
          <Text size="caption" tone="muted">
            Across Extensions, Connectors, Skills, and MCP
          </Text>
        </div>
      }
    >
      {totalCount === 0 ? (
        <EmptyState
          title="Nothing installed matches"
          line={
            q
              ? "Try clearing your search to view all installed items."
              : "Browse Extensions, Connectors, Skills, or MCP to add tools to this device."
          }
        />
      ) : (
        <div className="flex flex-col gap-4">
          {installedExtensions.length > 0 ? (
            <HubSection title="Extensions">
              {installedExtensions.map((entry) => {
                const info = markForExtension({
                  id: entry.id,
                  source: entry.source,
                  tags: entry.tags,
                });
                return (
                  <HubEntryRow
                    key={entry.id}
                    id={entry.id}
                    index={index++}
                    name={entry.name}
                    summary={entry.description}
                    source={entry.source}
                    meta={entry.version}
                    mark={info.mark}
                    fallbackIcon={info.fallback}
                    preview={entry.preview}
                    installed
                    live={Boolean(entry.enabled)}
                    statusLabel={entry.statusLabel ?? (entry.enabled ? "Active" : "Disabled")}
                    hasUpdate={entry.update}
                    actionLabel={entry.update ? "Update" : "Manage"}
                    onSelect={() => onOpen({ tab: "extensions", selectedId: entry.id })}
                    onAction={() => onOpen({ tab: "extensions", selectedId: entry.id })}
                  />
                );
              })}
            </HubSection>
          ) : null}

          {connectedConnectors.length > 0 ? (
            <HubSection title="Connectors">
              {connectedConnectors.map((entry) => (
                <HubEntryRow
                  key={entry.id}
                  id={entry.id}
                  index={index++}
                  name={entry.name}
                  summary={entry.summary}
                  source={entry.source}
                  mark={markForConnector(entry.id)}
                  fallbackIcon="connector"
                  installed
                  live
                  statusLabel="Connected"
                  actionLabel="Manage"
                  onSelect={() => onOpen({ tab: "connectors", selectedId: entry.id })}
                  onAction={() => onOpen({ tab: "connectors", selectedId: entry.id })}
                />
              ))}
            </HubSection>
          ) : null}

          {discoveredSkills.length > 0 ? (
            <HubSection title="Skills">
              {discoveredSkills.map((skill) => (
                <HubEntryRow
                  key={skill.id}
                  id={skill.id}
                  index={index++}
                  name={skill.name}
                  summary={skill.description || skill.skillFilePath}
                  source={skill.providers.map((p) => p.label).join(" · ")}
                  mark={markForEngine(skill.providers[0]?.id)}
                  fallbackIcon="skill"
                  installed
                  statusLabel="Discovered"
                  onSelect={() => onOpen({ tab: "skills", selectedId: skill.id })}
                />
              ))}
            </HubSection>
          ) : null}

          {localMcps.length > 0 || remoteMcps.length > 0 ? (
            <HubSection title="MCP">
              {localMcps.map((entry) => (
                <HubEntryRow
                  key={`local:${entry.id}`}
                  id={`local:${entry.id}`}
                  index={index++}
                  name={entry.name}
                  summary={engineLabel[entry.engine]}
                  source={entry.transport ?? undefined}
                  mark={markForEngine(entry.engine)}
                  fallbackIcon="mcp"
                  installed
                  live={entry.enabled}
                  statusLabel={entry.enabled ? "Enabled" : "Disabled"}
                  actionLabel="Manage"
                  onSelect={() => onOpen({ tab: "mcp", selectedId: `local:${entry.id}` })}
                  onAction={() => onOpen({ tab: "mcp", selectedId: `local:${entry.id}` })}
                />
              ))}
              {remoteMcps.map((entry) => (
                <HubEntryRow
                  key={`remote:${entry.id}`}
                  id={`remote:${entry.id}`}
                  index={index++}
                  name={entry.name}
                  summary={entry.description}
                  source="Remote MCP"
                  mark={markForMcp(entry.id)}
                  fallbackIcon="mcp"
                  installed
                  live
                  statusLabel="Connected"
                  actionLabel="Manage"
                  onSelect={() => onOpen({ tab: "mcp", selectedId: `remote:${entry.id}` })}
                  onAction={() => onOpen({ tab: "mcp", selectedId: `remote:${entry.id}` })}
                />
              ))}
            </HubSection>
          ) : null}
        </div>
      )}
    </HubRegistryLayout>
  );
}
