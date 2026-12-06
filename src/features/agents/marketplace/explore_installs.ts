import { useCallback, useEffect, useMemo } from "react";
import { useCachedResource } from "@/api/cache/cached_resource";
import { skillsHubAPI, type SkillRow, type SkillTargetId } from "@/features/engine-config/skills";
import { mcpAPI, useMcpInventory } from "@/features/engine-config/mcp";
import { openExternalLink } from "@/shared/platform/open_external_link";
import {
  registryInstalls,
  type ListingEntry,
  type McpEntry,
  type PluginEntry,
  type PluginOutcome,
} from "@/native/registry";
import { useEnginesList } from "@/features/agents/engines/engines_api";
import { directAppsAPI, listenDirectApps } from "@/features/agents/connected-apps/direct_api";

const skillTargets: Partial<Record<string, SkillTargetId>> = {
  claude: "claude",
  codex: "codex",
  grok: "grok",
  agy: "agy",
};

const mcpEngines = new Set(["claude", "codex", "grok", "agy"]);
const pluginEngines = new Set(["claude", "codex", "grok", "agy"]);

export const engineNames: Record<string, string> = {
  claude: "Claude Code",
  codex: "Codex",
  grok: "Grok",
  agy: "Antigravity",
};

export const supportedEngines = Object.keys(engineNames);

export type PluginPart = "skills" | "commands" | "agents" | "hooks" | "mcp";

export const pluginPartsTaken: Record<string, readonly PluginPart[]> = {
  claude: ["skills", "commands", "agents", "hooks", "mcp"],
  codex: ["skills", "mcp", "hooks"],
  grok: ["skills", "commands", "agents", "hooks", "mcp"],
  agy: ["skills", "agents", "hooks", "mcp"],
};

export function pluginWorksWith(includes: Partial<Record<PluginPart, unknown>> | undefined) {
  const parts = (Object.keys(includes ?? {}) as PluginPart[]).filter((part) => includes?.[part]);
  return supportedEngines.filter(
    (engine) => !parts.length || parts.some((part) => pluginPartsTaken[engine].includes(part)),
  );
}

export const invocationOf = (engine: string, name: string) =>
  engine === "codex" ? "$" + name : "/" + name;

export function engineCapabilities(id: string, name = id, supportsMcp?: boolean) {
  return {
    id,
    name,
    skills: skillTargets[id],
    mcp: mcpEngines.has(id) && supportsMcp !== false,
    plugins: pluginEngines.has(id),
  };
}

export function useReadyEngines() {
  const list = useEnginesList();
  return useMemo(
    () =>
      (list.data ?? [])
        .filter((engine) => engine.installed)
        .map((engine) => ({
          id: engine.id,
          name: engine.name,
          skills: skillTargets[engine.id],
          mcp: mcpEngines.has(engine.id) && engine.supportsMcp !== false,
          plugins: pluginEngines.has(engine.id),
        })),
    [list.data],
  );
}

const skillDirectory = (repo: string, path: string) =>
  path === "." || path === "" ? (repo.split("/")[1] ?? repo) : path;

export const skillKey = (repo: string, path: string) =>
  `${repo}:${skillDirectory(repo, path)}`.toLowerCase();

export function useSkillsHere() {
  const resource = useCachedResource("explore/skills-installed", () => skillsHubAPI.installed(), {
    persist: "device",
  });
  const byKey = useMemo(
    () => new Map((resource.data?.skills ?? []).map((row) => [row.id.toLowerCase(), row] as const)),
    [resource.data],
  );
  return {
    loaded: Boolean(resource.data),
    rows: resource.data?.skills ?? null,
    targets: resource.data?.targets ?? [],
    of: (entry: ListingEntry): SkillRow | undefined =>
      entry.source ? byKey.get(skillKey(entry.source.repo, entry.source.path)) : undefined,
    reload: resource.reload,
  };
}

export function installSkill(entry: ListingEntry, targets: SkillTargetId[]) {
  if (!entry.source) return Promise.reject(new Error("This skill names no repository."));
  const [repoOwner, repoName] = entry.source.repo.split("/");
  return skillsHubAPI.installFromRegistry(
    {
      name: entry.name,
      description: entry.description,
      directory: skillDirectory(entry.source.repo, entry.source.path),
      repoOwner,
      repoName,
      repoBranch: entry.source.commit,
      ...(entry.bundle
        ? {
            bundle: { url: entry.bundle.url, sha256: entry.bundle.sha256, size: entry.bundle.size },
          }
        : {}),
      registry: { id: entry.id, category: entry.category },
    },
    targets,
  );
}

const packageCommand = (entry: McpEntry): { command: string; args: string[] } | null => {
  const pkg = entry.package;
  if (!pkg) return null;
  const own = pkg.args ?? [];
  if (pkg.type === "npm")
    return { command: "npx", args: ["-y", `${pkg.identifier}@${pkg.version}`, ...own] };
  if (pkg.type === "pypi")
    return { command: "uvx", args: [`${pkg.identifier}==${pkg.version}`, ...own] };
  if (pkg.type === "oci")
    return {
      command: "docker",
      args: ["run", "-i", "--rm", `${pkg.identifier}:${pkg.version}`, ...own],
    };
  return null;
};

export const runsHere = (entry: McpEntry) => packageCommand(entry) !== null;

export function useMcpHere() {
  const inventory = useMcpInventory(null);
  const connections = useCachedResource("direct-apps/connections", () => directAppsAPI.list(), {
    persist: "device",
  });
  const { reload: reloadConnections } = connections;
  useEffect(() => {
    const stop = listenDirectApps(() => void reloadConnections());
    return () => {
      void stop.then((unlisten) => unlisten());
    };
  }, [reloadConnections]);
  const of = useCallback(
    (entry: McpEntry) => {
      const connection = entry.remote
        ? (connections.data ?? []).find((one) => one.url === entry.remote?.url)
        : undefined;
      const configured = (inventory.inventory?.engines ?? []).flatMap((engine) =>
        engine.config.entries.filter((one) => one.name === entry.id),
      );
      return { connection, configured };
    },
    [connections.data, inventory.inventory],
  );
  return {
    loaded: Boolean(inventory.inventory) && Boolean(connections.data),
    of,
    reload: () => {
      void inventory.reload();
      void connections.reload();
    },
    setEnabled: inventory.setEnabled,
  };
}

export async function connectRemote(entry: McpEntry) {
  if (!entry.remote) return;
  const { url } = await directAppsAPI.connect(entry.remote.url, entry.name);
  await openExternalLink(url);
}

export const disconnectRemote = (id: string) => directAppsAPI.disconnect(id);

export async function removePackage(entry: McpEntry, engines: string[]) {
  for (const engine of engines) await mcpAPI.remove(engine, entry.id);
  if (entry.env?.length) await registryInstalls.mcpKeys(entry.id, []);
}

export async function addPackage(entry: McpEntry, engines: string[], keys: [string, string][]) {
  const run = packageCommand(entry);
  if (!run) throw new Error(`${entry.name} doesn't run on this computer through Misty.`);
  const launch = keys.length ? await registryInstalls.mcpKeys(entry.id, keys) : null;
  const target = launch
    ? {
        transport: "stdio" as const,
        command: launch.command,
        args: [...launch.args, run.command, ...run.args],
      }
    : { transport: "stdio" as const, command: run.command, args: run.args };
  for (const engine of engines) {
    await mcpAPI.add({ engine, name: entry.id, target, env: [], headers: [] });
  }
}

export function useInstallRecords() {
  return useCachedResource("explore/registry-installs", () => registryInstalls.list());
}

export async function installPlugin(
  entry: PluginEntry,
  engines: ReturnType<typeof useReadyEngines>,
  ask: (engine: string, command: string) => Promise<boolean>,
) {
  if (!entry.bundle || !entry.source)
    throw new Error(`${entry.name} has no bundle in the registry yet.`);
  const native = engines.filter((engine) => engine.plugins).map((engine) => engine.id);
  const skillTargets = engines.flatMap((engine) =>
    !engine.plugins && engine.skills ? [engine.skills] : [],
  );
  if (!native.length && !skillTargets.length)
    throw new Error("Install an engine first: plugins go into each engine.");
  const request = {
    id: entry.id,
    name: entry.name,
    description: entry.description,
    repo: entry.source.repo,
    commit: entry.source.commit,
    path: entry.source.path,
    bundle: entry.bundle,
    native,
    skillTargets,
  };
  let outcome: PluginOutcome = await registryInstalls.installPlugin(request);
  while (outcome.result === "confirmCommand") {
    const asked = outcome;
    const engine = engines.find((one) => one.id === asked.engine)?.name ?? asked.engine;
    const command = asked.command;
    if (!(await ask(engine, command.command))) return null;
    outcome = await registryInstalls.installPlugin({ ...request, accept: command.sha256 });
  }
  return outcome.placed;
}
