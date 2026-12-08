import { computerKit, type KitKind, type MissingKitItem } from "./agent_kit";

export interface KitInstallOutcome {
  installed: string[];
  signIns: string[];
  left: MissingKitItem[];
  failed: string[];
}

const idsOf = (missing: MissingKitItem[], kind: KitKind) =>
  missing.filter((item) => item.kind === kind).map((item) => item.id);

export async function installKit(
  missing: MissingKitItem[],
  engineId: string,
): Promise<KitInstallOutcome> {
  const outcome: KitInstallOutcome = { installed: [], signIns: [], left: [], failed: [] };
  const leave = (kind: KitKind, id: string) => outcome.left.push({ kind, id });

  // Misty doesn't install servers or connectors; each engine manages its own.
  for (const id of idsOf(missing, "mcp_servers")) leave("mcp_servers", id);
  for (const id of idsOf(missing, "connectors")) leave("connectors", id);
  await computerKit(true);
  return outcome;
}
