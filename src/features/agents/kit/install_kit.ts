import { registryShards, type McpEntry, type PluginEntry } from "@/native/registry";
import { listEngines } from "@/features/agents/engines/engines_api";
import {
  addPackage,
  connectRemote,
  engineCapabilities,
  installPlugin,
  installSkill,
  runsHere,
} from "@/features/agents/marketplace/explore_installs";
import type { SkillTargetId } from "@/features/engine-config/skills";
import { computerKit, type KitKind, type MissingKitItem } from "./agent_kit";

export interface KitInstallOutcome {
  installed: string[];
  signIns: string[];
  left: MissingKitItem[];
  failed: string[];
}

const idsOf = (missing: MissingKitItem[], kind: KitKind) =>
  missing.filter((item) => item.kind === kind).map((item) => item.id);

async function engineOf(engine: string) {
  const listed = await listEngines().catch(() => []);
  const found = listed.find((item) => item.id === engine);
  return engineCapabilities(engine, found?.name ?? engine, found?.supportsMcp);
}

const message = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

export async function installKit(
  missing: MissingKitItem[],
  engineId: string,
): Promise<KitInstallOutcome> {
  const outcome: KitInstallOutcome = { installed: [], signIns: [], left: [], failed: [] };
  const engine = await engineOf(engineId);
  const leave = (kind: KitKind, id: string) => outcome.left.push({ kind, id });

  const skillIds = idsOf(missing, "skills");
  if (skillIds.length) {
    const entries = await registryShards.find("skills", skillIds).catch(() => []);
    for (const id of skillIds) {
      const entry = entries.find((item) => item.id === id);
      if (!entry || !engine.skills) {
        leave("skills", id);
        continue;
      }
      try {
        await installSkill(entry, [engine.skills as SkillTargetId]);
        outcome.installed.push(entry.name);
      } catch (reason) {
        outcome.failed.push(`${entry.name}: ${message(reason)}`);
      }
    }
  }

  const pluginIds = idsOf(missing, "plugins");
  if (pluginIds.length) {
    const entries = (await registryShards
      .find("plugins", pluginIds)
      .catch(() => [])) as PluginEntry[];
    for (const id of pluginIds) {
      const entry = entries.find((item) => item.id === id);
      if (!entry) {
        leave("plugins", id);
        continue;
      }
      try {
        const placed = await installPlugin(entry, [engine], async () => false);
        if (placed) outcome.installed.push(entry.name);
        else leave("plugins", id);
      } catch (reason) {
        outcome.failed.push(`${entry.name}: ${message(reason)}`);
      }
    }
  }

  const serverIds = idsOf(missing, "mcp_servers");
  if (serverIds.length) {
    const entries = (await registryShards.find("mcps", serverIds).catch(() => [])) as McpEntry[];
    for (const id of serverIds) {
      const entry = entries.find((item) => item.id === id);
      if (!entry) {
        leave("mcp_servers", id);
        continue;
      }
      try {
        if (entry.remote) {
          await connectRemote(entry);
          outcome.signIns.push(entry.name);
        } else if (entry.env?.length || !runsHere(entry) || !engine.mcp) {
          leave("mcp_servers", id);
        } else {
          await addPackage(entry, [engine.id], []);
          outcome.installed.push(entry.name);
        }
      } catch (reason) {
        outcome.failed.push(`${entry.name}: ${message(reason)}`);
      }
    }
  }

  for (const id of idsOf(missing, "connectors")) leave("connectors", id);
  await computerKit(true);
  return outcome;
}
