import { registryShards, type McpEntry } from "@/native/registry";
import { listEngines } from "@/features/agents/engines/engines_api";
import { addPackage, connectRemote, runsHere, takesMcp } from "./mcp_installs";
import { computerKit, type KitKind, type MissingKitItem } from "./agent_kit";

export interface KitInstallOutcome {
  installed: string[];
  signIns: string[];
  left: MissingKitItem[];
  failed: string[];
}

const idsOf = (missing: MissingKitItem[], kind: KitKind) =>
  missing.filter((item) => item.kind === kind).map((item) => item.id);

const message = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

export async function installKit(
  missing: MissingKitItem[],
  engineId: string,
): Promise<KitInstallOutcome> {
  const outcome: KitInstallOutcome = { installed: [], signIns: [], left: [], failed: [] };
  const listed = await listEngines().catch(() => []);
  const mcp = takesMcp(engineId, listed.find((item) => item.id === engineId)?.supportsMcp);
  const leave = (kind: KitKind, id: string) => outcome.left.push({ kind, id });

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
        } else if (entry.env?.length || !runsHere(entry) || !mcp) {
          leave("mcp_servers", id);
        } else {
          await addPackage(entry, [engineId], []);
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
