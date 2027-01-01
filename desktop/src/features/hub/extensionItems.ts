import type { ExtensionItem } from "@misty/agent-kit/extensions/extensionItems";
import type {
  ListedExtension,
  ListedExtensionRepo,
  ScannedExtensionRepo,
} from "@misty/agent-kit/extensions/extensionRequests";
import type { catalogRows } from "@features/agents/skillLibrary";
import { OFFERED_ENGINES } from "@features/agents/engine-config/channels";
import { OFFICIAL_REMOTE_MCP_DIRECTORY } from "@features/agents/engine-config/mcpDirectory";
import { engineLabel, type McpConfigEntry } from "@features/agents/engine-config/mcpInventory";
import type { MistyExtension } from "@features/settings/extensions/adapter";
import type {
  AddedExtensionRepo,
  ExtensionBinding,
} from "@features/settings/extensions/githubRepos";
import { markForEngine, markForMcp } from "./brandHelpers";
import {
  managedSourceLabel,
  skillSlugOf,
  type ImportSkillsResult,
  type ManagedSkillRecord,
  type ProjectSkillItem,
  type SkillContentView,
  type UpdateSkillResult,
} from "./skillManagement";

export {
  extensionFacts,
  kindLabel,
  visibleExtensions,
  type HubTab,
} from "@misty/agent-kit/extensions/extensionItems";

export interface BotOption {
  id: string;
  name: string;
}

export interface UnifiedExtensionItem
  extends ExtensionItem, Partial<Pick<ListedExtension, "config" | "signIn">> {
  skillSlug?: string;
  skillContent?: string;
  sourceKind?: string;
  sourceRef?: string;
  editable?: boolean;
  updatableFromSource?: boolean;
  locallyEdited?: boolean;
  onPrimaryAction?: () => void | Promise<void>;
  onUpdate?: () => void | Promise<void>;
  onUninstall?: () => void | Promise<void>;
  onSaveEdit?: (input: {
    name: string;
    description: string;
    instructions: string;
  }) => Promise<void>;
  onUpdateFromSource?: (force?: boolean) => Promise<UpdateSkillResult | void>;
}

/** The skills and MCP servers of one computer, and what can be done with them from here. */
export interface ExtensionHub {
  items: readonly UnifiedExtensionItem[];
  bots: readonly BotOption[];
  repos: readonly ListedExtensionRepo[];
  busyId: string | null;
  refresh(): Promise<void>;
  /** Reads a repository and checks it. Nothing is added yet. */
  scanRepo(url: string): Promise<ScannedExtensionRepo>;
  addRepo(repo: ScannedExtensionRepo): Promise<void>;
  removeRepo(url: string): void;
  toggleEngine(id: string, engine: string, on: boolean): void;
  toggleBot(id: string, bot: string, on: boolean): void;
  /** Sets the Bot assignment list for a skill (`[]` = Off, `["*"]` = All bots, or specific Bot IDs). */
  setSkillBots?(id: string, bots: string[]): void;
  importLocalSkills?(params: {
    folderPath: string;
    selectedSlugs?: string[];
    previewOnly?: boolean;
  }): Promise<ImportSkillsResult>;
  importNpxSkills?(params: {
    source: string;
    selectedSlugs?: string[];
    previewOnly?: boolean;
  }): Promise<ImportSkillsResult>;
  createSkill?(input: {
    name: string;
    description: string;
    instructions: string;
  }): Promise<ManagedSkillRecord>;
  readSkillContent?(extensionId: string): Promise<SkillContentView>;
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
  deleteManagedSkill?: (skillId: string, name: string) => Promise<void>;
  editSkill?: (
    skillId: string,
    input: { name: string; description: string; instructions: string },
  ) => Promise<void>;
  updateManagedSkill?: (skillId: string, force?: boolean) => Promise<UpdateSkillResult | void>;
}

export interface ExtensionItemSources {
  localServers: readonly McpConfigEntry[];
  localSkills: ReturnType<typeof catalogRows>;
  managedSkills?: readonly ManagedSkillRecord[];
  projectSkills?: readonly ProjectSkillItem[];
  connections: readonly HubConnection[];
  repos: readonly AddedExtensionRepo[];
  pendingUpdates: Readonly<Record<string, AddedExtensionRepo>>;
  installedIds: readonly string[];
  bindings: Readonly<Record<string, ExtensionBinding>>;
  /** Optional map of `botId -> card.allowed_mcp_servers` so MCP toggles reflect signed Bot cards. */
  botAllowedMcpByBot?: Readonly<Record<string, readonly string[]>>;
}

export function extensionItems(
  sources: ExtensionItemSources,
  actions: ExtensionItemActions,
): UnifiedExtensionItem[] {
  const managed = sources.managedSkills ?? [];
  const managedIds = new Set(managed.map((skill) => skill.skillId));
  const managedPaths = new Set(managed.map((skill) => skill.filePath).filter(Boolean));
  const filteredLocalSkills = sources.localSkills.filter(
    (skill) => !skill.skillFilePath || !managedPaths.has(skill.skillFilePath),
  );
  const localPaths = new Set([
    ...managedPaths,
    ...filteredLocalSkills.map((skill) => skill.skillFilePath).filter(Boolean),
  ]);
  const projectSkills = (sources.projectSkills ?? []).filter(
    (skill) => !localPaths.has(skill.path),
  );

  const mergedLocalSkills = dedupeLocalSkills(filteredLocalSkills, sources.bindings);

  return [
    ...sources.localServers.map((entry) =>
      localServer(entry, sources.bindings, sources.botAllowedMcpByBot),
    ),
    ...managed.map((skill) => managedSkillItem(skill, sources.bindings, actions)),
    ...projectSkills.map((skill) => projectSkillItem(skill, sources.bindings)),
    ...mergedLocalSkills,
    ...directoryItems(sources, actions),
    ...sources.repos.flatMap((repo) =>
      repo.extensions
        .filter((extension) => !managedIds.has(extension.id))
        .map((extension) => repoItem(repo, extension, sources, actions)),
    ),
  ];
}

function dedupeLocalSkills(
  skills: ExtensionItemSources["localSkills"],
  bindings: ExtensionItemSources["bindings"],
): UnifiedExtensionItem[] {
  const byKey = new Map<
    string,
    {
      primary: ExtensionItemSources["localSkills"][number];
      description: string;
      providers: string[];
    }
  >();

  for (const skill of skills) {
    const key = (skill.name || skill.id).trim().toLowerCase();
    const providerIds = skill.providers.map((provider) => provider.id);
    const existing = byKey.get(key);
    if (!existing) {
      byKey.set(key, {
        primary: skill,
        description: skill.description?.trim() ?? "",
        providers: [...new Set(providerIds)],
      });
    } else {
      if (!existing.description && skill.description?.trim()) {
        existing.description = skill.description.trim();
      }
      for (const providerId of providerIds) {
        if (!existing.providers.includes(providerId)) {
          existing.providers.push(providerId);
        }
      }
    }
  }

  return [...byKey.values()].map(({ primary, description, providers }) => {
    const orderedProviders = [
      ...OFFERED_ENGINES.filter((engine) => providers.includes(engine)),
      ...providers.filter((engine) => !(OFFERED_ENGINES as readonly string[]).includes(engine)),
    ];
    const id = `local-skill:${primary.id}`;
    const singleProvider = orderedProviders.length === 1 ? orderedProviders[0] : undefined;
    const source =
      orderedProviders.length > 1
        ? `Synced across ${orderedProviders.length} local CLIs`
        : singleProvider
          ? `Local CLI, ${engineLabel[singleProvider as keyof typeof engineLabel] ?? singleProvider}`
          : "Local CLI";
    return {
      id,
      name: primary.name,
      kind: "skill",
      source,
      description: description || `Discovered at ${primary.skillFilePath}`,
      mark: singleProvider ? markForEngine(singleProvider) : undefined,
      installed: true,
      path: primary.skillFilePath,
      skillSlug: skillSlugOf(primary.name),
      sourceKind: "local-cli",
      editable: false,
      ...enabledFor(id, bindings, orderedProviders),
    };
  });
}

function enabledMcpBots(
  id: string,
  bindings: ExtensionItemSources["bindings"],
  botAllowedMcpByBot?: ExtensionItemSources["botAllowedMcpByBot"],
): string[] {
  const hubBots = (bindings[id]?.bots ?? []).filter((botId) => botId !== "*");
  if (!botAllowedMcpByBot) return hubBots;
  return hubBots.filter((botId) => (botAllowedMcpByBot[botId] ?? []).includes(id));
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

function localServer(
  entry: McpConfigEntry,
  bindings: ExtensionItemSources["bindings"],
  botAllowedMcpByBot?: ExtensionItemSources["botAllowedMcpByBot"],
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
    enabledEngines: bindings[id]?.engines ?? [entry.engine],
    enabledBots: enabledMcpBots(id, bindings, botAllowedMcpByBot),
  };
}

function managedSkillItem(
  skill: ManagedSkillRecord,
  bindings: ExtensionItemSources["bindings"],
  actions: ExtensionItemActions,
): UnifiedExtensionItem {
  const hasExternalSource = Boolean(skill.sourceRef) && skill.sourceKind !== "authored";
  return {
    id: skill.skillId,
    name: skill.name,
    kind: "skill",
    source: managedSourceLabel(skill.sourceKind, skill.sourceRef),
    description: skill.description || `Managed skill at ${skill.filePath}`,
    installed: true,
    path: skill.filePath,
    skillSlug: skill.slug,
    skillContent: skill.content,
    sourceKind: skill.sourceKind,
    sourceRef: skill.sourceRef,
    editable: true,
    updatableFromSource: hasExternalSource,
    locallyEdited: skill.locallyEdited,
    ...enabledFor(skill.skillId, bindings),
    onUninstall: actions.deleteManagedSkill
      ? () => actions.deleteManagedSkill?.(skill.skillId, skill.name)
      : undefined,
    onSaveEdit: actions.editSkill ? (input) => actions.editSkill!(skill.skillId, input) : undefined,
    onUpdateFromSource:
      hasExternalSource && actions.updateManagedSkill
        ? (force) => actions.updateManagedSkill!(skill.skillId, force)
        : undefined,
  };
}

function projectSkillItem(
  skill: ProjectSkillItem,
  bindings: ExtensionItemSources["bindings"],
): UnifiedExtensionItem {
  return {
    id: skill.id,
    name: skill.name,
    kind: "skill",
    source: `Project, ${skill.folderName}`,
    description: skill.description || `Project skill in ${skill.folderName}`,
    installed: true,
    path: skill.path,
    skillSlug: skillSlugOf(skill.name),
    sourceKind: "project",
    editable: false,
    ...enabledFor(skill.id, bindings),
  };
}

function directoryItems(
  { connections, bindings, botAllowedMcpByBot }: ExtensionItemSources,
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
      enabledEngines: bindings[id]?.engines ?? [...OFFERED_ENGINES],
      enabledBots: enabledMcpBots(id, bindings, botAllowedMcpByBot),
      onPrimaryAction: () => actions.connectApp(id, entry.url, entry.name),
      onUninstall: connection ? () => actions.disconnectApp(connection) : undefined,
    };
  });
}

function repoItem(
  repo: AddedExtensionRepo,
  extension: MistyExtension,
  { connections, pendingUpdates, installedIds, bindings, botAllowedMcpByBot }: ExtensionItemSources,
  actions: ExtensionItemActions,
): UnifiedExtensionItem {
  const pending = pendingUpdates[repo.repoUrl];
  const transport = extension.kind === "mcp" ? extension.transport : undefined;
  const remoteUrl = transport && transport.type !== "stdio" ? transport.url : undefined;
  const connected = Boolean(remoteUrl) && connections.some((app) => app.url === remoteUrl);
  const installed = connected || installedIds.includes(extension.id);
  const enabledBots =
    extension.kind === "mcp"
      ? enabledMcpBots(extension.id, bindings, botAllowedMcpByBot)
      : (bindings[extension.id]?.bots ?? []);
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
    skillSlug: extension.kind === "skill" ? skillSlugOf(extension.name) : undefined,
    skillContent: extension.kind === "skill" ? extension.content : undefined,
    sourceKind: "repo",
    sourceRef: repo.repoUrl,
    editable: extension.kind === "skill" && installed,
    url: remoteUrl,
    commandSummary:
      transport?.type === "stdio"
        ? [transport.command, ...(transport.args ?? [])].join(" ")
        : undefined,
    enabledEngines: bindings[extension.id]?.engines ?? [...OFFERED_ENGINES],
    enabledBots,
    onPrimaryAction: () => actions.installFromRepo(repo, extension, remoteUrl),
    onUpdate: pending ? () => actions.updateRepo(repo.repoUrl) : undefined,
    onUninstall: () => actions.uninstall(extension.id, extension.name),
    onSaveEdit:
      extension.kind === "skill" && installed && actions.editSkill
        ? (input) => actions.editSkill!(extension.id, input)
        : undefined,
  };
}
