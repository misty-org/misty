import type { catalogRows } from "@/features/agents/skill_library";
import { ENGINE_NAMES, OFFERED_ENGINES, type EngineId } from "@/features/engine-config/channels";
import { OFFICIAL_REMOTE_MCP_DIRECTORY } from "@/features/engine-config/mcp_directory";
import { engineLabel, type McpConfigEntry } from "@/features/engine-config/mcp_inventory";
import type { MistyExtension } from "@/features/extensions/adapter";
import type { AddedExtensionRepo, ExtensionBinding } from "@/features/extensions/github_repos";
import type { SecurityVerdict } from "@/features/extensions/security";
import { markForEngine, markForMcp } from "./brand_helpers";

export type HubTab = "installed" | "available" | "updates" | "all";

export interface BotOption {
  id: string;
  name: string;
}

export interface UnifiedExtensionItem {
  id: string;
  name: string;
  kind: "mcp" | "skill" | "builtin";
  source: string;
  description: string;
  version?: string;
  mark?: string;
  installed: boolean;
  builtin?: boolean;
  connected?: boolean;
  securityVerdict?: SecurityVerdict;
  hasUpdate?: boolean;
  updateCommitSha?: string;
  path?: string;
  url?: string;
  commandSummary?: string;
  writable?: boolean;
  enabledEngines: string[];
  enabledBots: string[];
  onPrimaryAction?: () => void | Promise<void>;
  onUpdate?: () => void | Promise<void>;
  onUninstall?: () => void | Promise<void>;
}

export interface HubConnection {
  id: string;
  name: string;
  url: string;
}

export interface ExtensionItemActions {
  connectApp: (id: string, url: string, name: string) => Promise<void>;
  disconnectApp: (connection: HubConnection) => Promise<void>;
  installFromRepo: (
    repo: AddedExtensionRepo,
    extension: MistyExtension,
    remoteUrl?: string,
  ) => Promise<void>;
  uninstall: (id: string, name: string) => void;
  updateRepo: (repoUrl: string) => void;
}

export interface ExtensionItemSources {
  localServers: readonly McpConfigEntry[];
  localSkills: ReturnType<typeof catalogRows>;
  connections: readonly HubConnection[];
  repos: readonly AddedExtensionRepo[];
  pendingUpdates: Readonly<Record<string, AddedExtensionRepo>>;
  installedIds: readonly string[];
  bindings: Readonly<Record<string, ExtensionBinding>>;
}

export function extensionItems(
  sources: ExtensionItemSources,
  actions: ExtensionItemActions,
): UnifiedExtensionItem[] {
  return [
    localSource(sources.localSkills.length),
    ...sources.localServers.map((entry) => localServer(entry, sources.bindings)),
    ...sources.localSkills.map((skill) => localSkill(skill, sources.bindings)),
    ...directoryItems(sources, actions),
    ...sources.repos.flatMap((repo) =>
      repo.extensions.map((extension) => repoItem(repo, extension, sources, actions)),
    ),
  ];
}

function enabledFor(
  id: string,
  bindings: ExtensionItemSources["bindings"],
  engines: readonly string[] = OFFERED_ENGINES,
) {
  return {
    enabledEngines: bindings[id]?.engines ?? [...engines],
    enabledBots: bindings[id]?.bots ?? [],
  };
}

function localSource(skills: number): UnifiedExtensionItem {
  return {
    id: "builtin:local-source",
    name: "Local Source",
    kind: "builtin",
    source: `${skills} local skill${skills === 1 ? "" : "s"}`,
    description: "Skills and MCP configs discovered automatically on this computer.",
    installed: true,
    builtin: true,
    enabledEngines: [...OFFERED_ENGINES],
    enabledBots: [],
  };
}

function localServer(
  entry: McpConfigEntry,
  bindings: ExtensionItemSources["bindings"],
): UnifiedExtensionItem {
  const id = `local-mcp:${entry.id}`;
  return {
    id,
    name: entry.name,
    kind: "mcp",
    source: [engineLabel[entry.engine], entry.transport].filter(Boolean).join(", "),
    description: entry.url ?? entry.command ?? "Local MCP server",
    mark: markForEngine(entry.engine),
    installed: true,
    url: entry.url ?? undefined,
    path: entry.command ?? undefined,
    writable: entry.writable,
    ...enabledFor(id, bindings, [entry.engine]),
  };
}

function localSkill(
  skill: ExtensionItemSources["localSkills"][number],
  bindings: ExtensionItemSources["bindings"],
): UnifiedExtensionItem {
  const id = `local-skill:${skill.id}`;
  return {
    id,
    name: skill.name,
    kind: "skill",
    source: "Local CLI",
    description: skill.description || `Discovered at ${skill.skillFilePath}`,
    mark: markForEngine(skill.providers[0]?.id),
    installed: true,
    path: skill.skillFilePath,
    ...enabledFor(
      id,
      bindings,
      skill.providers.map((provider) => provider.id),
    ),
  };
}

function directoryItems(
  { connections, bindings }: ExtensionItemSources,
  actions: ExtensionItemActions,
): UnifiedExtensionItem[] {
  return OFFICIAL_REMOTE_MCP_DIRECTORY.map((entry) => {
    const id = `remote:${entry.id}`;
    const connection = connections.find((app) => app.url === entry.url);
    return {
      id,
      name: entry.name,
      kind: "mcp",
      source: `${entry.publisher}, remote`,
      description: entry.description,
      mark: markForMcp(entry.id),
      installed: Boolean(connection),
      connected: Boolean(connection),
      url: entry.url,
      ...enabledFor(id, bindings),
      onPrimaryAction: () => actions.connectApp(id, entry.url, entry.name),
      onUninstall: connection ? () => actions.disconnectApp(connection) : undefined,
    };
  });
}

function repoItem(
  repo: AddedExtensionRepo,
  extension: MistyExtension,
  { connections, pendingUpdates, installedIds, bindings }: ExtensionItemSources,
  actions: ExtensionItemActions,
): UnifiedExtensionItem {
  const pending = pendingUpdates[repo.repoUrl];
  const transport = extension.kind === "mcp" ? extension.transport : undefined;
  const remoteUrl = transport && transport.type !== "stdio" ? transport.url : undefined;
  const connected = Boolean(remoteUrl) && connections.some((app) => app.url === remoteUrl);
  const installed = connected || installedIds.includes(extension.id);
  return {
    id: extension.id,
    name: extension.name,
    kind: extension.kind,
    source: `${repo.owner}/${repo.repo}`,
    description: extension.description,
    version: extension.version,
    mark: extension.kind === "mcp" ? markForMcp(extension.name) : undefined,
    installed,
    connected,
    securityVerdict: repo.security.verdict,
    hasUpdate: Boolean(pending) && installed,
    updateCommitSha: pending?.commitSha,
    path: extension.kind === "skill" ? extension.path : undefined,
    url: remoteUrl,
    commandSummary:
      transport?.type === "stdio"
        ? [transport.command, ...(transport.args ?? [])].join(" ")
        : undefined,
    ...enabledFor(extension.id, bindings),
    onPrimaryAction: () => actions.installFromRepo(repo, extension, remoteUrl),
    onUpdate: pending ? () => actions.updateRepo(repo.repoUrl) : undefined,
    onUninstall: () => actions.uninstall(extension.id, extension.name),
  };
}

export function visibleExtensions(
  items: readonly UnifiedExtensionItem[],
  tab: HubTab,
  query: string,
): UnifiedExtensionItem[] {
  const wanted = query.trim().toLowerCase();
  return items.filter((item) => {
    if (tab === "installed" && !item.installed) return false;
    if (tab === "available" && item.installed) return false;
    if (tab === "updates" && !item.hasUpdate) return false;
    return `${item.name} ${item.source} ${item.description} ${kindLabel(item.kind)}`
      .toLowerCase()
      .includes(wanted);
  });
}

export function kindLabel(kind: UnifiedExtensionItem["kind"]): string {
  return kind === "mcp" ? "MCP" : kind === "skill" ? "Skill" : "Built-in";
}

export function extensionFacts(item: UnifiedExtensionItem): string {
  const facts = [
    item.builtin ? null : kindLabel(item.kind),
    item.version ? `v${item.version}` : null,
    item.source,
  ];
  if (item.installed && !item.builtin && item.enabledEngines.length > 0) {
    const all = item.enabledEngines.length === OFFERED_ENGINES.length;
    const names = item.enabledEngines.map((id) => ENGINE_NAMES[id as EngineId] ?? id);
    facts.push(
      `on ${all ? "all engines" : new Intl.ListFormat("en", { type: "conjunction" }).format(names)}`,
    );
  }
  return facts.filter(Boolean).join(", ");
}
