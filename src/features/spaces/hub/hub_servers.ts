import type { McpInventory } from "@/features/engine-config/mcp";

export interface HubServer {
  name: string;
  engines: string[];
}

export function hubServers(inventory: McpInventory | null, used: readonly string[]): HubServer[] {
  const found = new Map<string, Set<string>>();
  for (const engine of inventory?.engines ?? [])
    for (const entry of engine.config.entries) {
      if (!entry.enabled || entry.name === "misty") continue;
      const engines = found.get(entry.name) ?? new Set<string>();
      found.set(entry.name, engines.add(engine.id));
    }
  if (inventory) for (const name of used) if (!found.has(name)) found.set(name, new Set());
  return [...found]
    .map(([name, engines]) => ({ name, engines: [...engines] }))
    .sort((a, b) => a.name.localeCompare(b.name));
}

export function splitCommand(line: string): string[] {
  return [...line.matchAll(/"([^"]*)"|'([^']*)'|(\S+)/g)].map(
    (match) => match[1] ?? match[2] ?? match[3] ?? "",
  );
}
