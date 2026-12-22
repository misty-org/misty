import type { PluginCardEntry } from "@misty/ui";
import type { RemoteMcpDirectoryEntry } from "./mcp_directory";
import type {
  DirectAppConnection,
  DiscoveredProviderSkill,
  HostPluginInfo,
} from "./use_unified_extensions";

export function hostPluginCard(plugin: HostPluginInfo): PluginCardEntry {
  const tags = [plugin.runtime ?? "herdr"];
  if (plugin.commands.length) tags.push("Commands");
  if (plugin.hooks.length) tags.push("Hooks");
  return {
    id: `host:${plugin.name}`,
    name: plugin.name,
    version: plugin.version,
    source: "Herdr Shell",
    description: plugin.description,
    enabled: plugin.enabled,
    statusLabel: plugin.enabled ? (plugin.running ? "Running" : "Enabled") : "Disabled",
    tags,
  };
}

export function providerSkillCard(skill: DiscoveredProviderSkill): PluginCardEntry {
  return {
    id: `skill:${skill.provider}:${skill.id}:${skill.path}`,
    name: skill.name,
    version: skill.provider,
    source: "Provider CLI",
    description: skill.description || `Discovered from ${skill.scope} (${skill.path}).`,
    enabled: true,
    statusLabel: "Discovered",
    actionLabel: "Inspect",
    tags: [skill.provider, "Skills"],
  };
}

export function remoteMcpCard(
  entry: RemoteMcpDirectoryEntry,
  connection?: DirectAppConnection,
): PluginCardEntry {
  return {
    id: `mcp:${entry.id}`,
    name: entry.name,
    version: "OAuth 2.1",
    source: "Remote MCP",
    description: entry.description,
    enabled: connection ? true : undefined,
    statusLabel: connection ? "Connected" : undefined,
    actionLabel: connection ? "Manage" : "Connect",
    tags: [entry.category, "Remote MCP"],
  };
}
