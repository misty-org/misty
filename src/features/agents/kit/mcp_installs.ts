import { mcpAPI } from "@/features/engine-config/mcp";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { registryInstalls, type McpEntry } from "@/native/registry";
import { directAppsAPI } from "@/features/agents/connected-apps/direct_api";

const mcpEngines = new Set(["claude", "codex", "grok", "agy"]);

export const takesMcp = (id: string, supportsMcp?: boolean) =>
  mcpEngines.has(id) && supportsMcp !== false;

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

export async function connectRemote(entry: McpEntry) {
  if (!entry.remote) return;
  const { url } = await directAppsAPI.connect(entry.remote.url, entry.name);
  await openExternalLink(url);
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
