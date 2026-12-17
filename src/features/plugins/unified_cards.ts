import type { PluginCardEntry, PluginReviewProps } from "@misty/ui";
import type { RemoteMcpDirectoryEntry } from "./mcp_directory";
import type {
  DirectAppConnection,
  DiscoveredProviderSkill,
  HostPluginInfo,
} from "./use_unified_extensions";

export type UnifiedReviewTarget =
  | { kind: "host"; name: string }
  | { kind: "skill"; id: string }
  | { kind: "mcp"; id: string };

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

export function buildUnifiedReview(
  target: UnifiedReviewTarget,
  data: {
    hostPlugins: readonly HostPluginInfo[];
    providerSkills: readonly DiscoveredProviderSkill[];
    mcpEntries: readonly RemoteMcpDirectoryEntry[];
    connectedApps: readonly DirectAppConnection[];
  },
  actions: {
    onToggleHost: (name: string, enabled: boolean) => void;
    onRemoveHost?: (name: string) => Promise<void>;
    onUpdateHost?: (plugin: HostPluginInfo) => void;
    onConnectMcp: (entry: RemoteMcpDirectoryEntry) => void;
    onDisconnectMcp: (id: string) => Promise<void>;
  },
): Omit<PluginReviewProps, "onClose" | "busy" | "error"> | null {
  if (target.kind === "host") {
    const plugin = data.hostPlugins.find((item) => item.name === target.name);
    if (!plugin) return null;
    const contributions = [
      ...plugin.commands.map((cmd) => ({ label: cmd, detail: "Shell command" })),
      ...plugin.hooks.map((hook) => ({ label: hook, detail: "Event hook" })),
      ...plugin.keybindings.map((kb) => ({ label: kb, detail: "Keybinding" })),
      { label: "Manifest", detail: plugin.path },
    ];
    return {
      entry: hostPluginCard(plugin),
      profile: plugin.runtime ?? "herdr-native",
      permissions: plugin.permissions,
      warnings: [],
      blocked: [],
      contributions,
      accessNote:
        "Discovered from ~/.misty/plugins or ~/.config/herdr/plugins on this device. Toggling, updating, or removing updates host plugin state.",
      onToggle: () => actions.onToggleHost(plugin.name, !plugin.enabled),
      onRemove: actions.onRemoveHost ? () => actions.onRemoveHost!(plugin.name) : undefined,
      onReviewUpdate:
        actions.onUpdateHost && plugin.source ? () => actions.onUpdateHost!(plugin) : undefined,
    };
  }

  if (target.kind === "skill") {
    const skill = data.providerSkills.find(
      (item) => `${item.provider}:${item.id}:${item.path}` === target.id,
    );
    if (!skill) return null;
    return {
      entry: providerSkillCard(skill),
      profile: "read-only",
      permissions: [],
      warnings: [],
      blocked: [],
      contributions: [
        { label: "Provider", detail: skill.provider },
        { label: "Scope", detail: skill.scope },
        { label: "Location", detail: skill.path },
      ],
      accessNote:
        "Discovered read-only from your local provider CLI folder. Misty never modifies ~/.claude, ~/.codex, or other CLI configs.",
    };
  }

  const entry = data.mcpEntries.find((item) => item.id === target.id);
  if (!entry) return null;
  const connection = data.connectedApps.find((app) => app.url === entry.url);
  return {
    entry: remoteMcpCard(entry, connection),
    profile: "remote-mcp",
    permissions: ["oauth:dcr", "mcp:remote"],
    warnings: [],
    blocked: [],
    contributions: [
      { label: "Endpoint", detail: entry.url },
      { label: "Publisher", detail: entry.publisher },
      { label: "Auth", detail: "Keyless OAuth 2.1 Dynamic Client Registration (DCR)" },
    ],
    accessNote:
      "Connects directly to the vendor's official Remote MCP endpoint via keyless OAuth 2.1 DCR. Tokens stay in your local OS keychain.",
    installLabel: "Connect",
    removeLabel: "Disconnect",
    onInstall: !connection ? () => actions.onConnectMcp(entry) : undefined,
    onRemove: connection ? () => actions.onDisconnectMcp(connection.id) : undefined,
  };
}
