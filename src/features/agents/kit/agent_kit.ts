import { useEffect, useMemo, useState } from "react";
import type { AgentProfileInput } from "@/shared/schemas";
import { skillsHubAPI } from "@/features/engine-config/skills";
import { mcpAPI } from "@/features/engine-config/mcp";
import { registryInstalls } from "@/native/registry";
import { directAppsAPI } from "@/features/agents/connected-apps/direct_api";
import { hasTauriInternals } from "@/shared/platform/tauri";

export const kitKinds = ["skills", "plugins", "mcp_servers", "connectors"] as const;
export type KitKind = (typeof kitKinds)[number];
export type AgentKit = Record<KitKind, string[]>;

export const kitKindNames: Record<KitKind, string> = {
  skills: "Skills",
  plugins: "Plugins",
  mcp_servers: "MCP servers",
  connectors: "Connectors",
};

export function kitOf(agent: Pick<AgentProfileInput, KitKind>): AgentKit {
  return {
    skills: agent.skills ?? [],
    plugins: agent.plugins ?? [],
    mcp_servers: agent.mcp_servers ?? [],
    connectors: agent.connectors ?? [],
  };
}

export const kitIsEmpty = (kit: AgentKit) => kitKinds.every((kind) => !kit[kind].length);

export interface KitItem {
  id: string;
  name: string;
  engines: string[];
}

export type ComputerKit = Record<KitKind, KitItem[]>;

const emptyComputer = (): ComputerKit => ({
  skills: [],
  plugins: [],
  mcp_servers: [],
  connectors: [],
});

async function readComputerKit(): Promise<ComputerKit> {
  if (!hasTauriInternals()) return emptyComputer();
  const [skills, installs, mcp, apps] = await Promise.all([
    skillsHubAPI.installed().catch(() => null),
    registryInstalls.list().catch(() => []),
    mcpAPI.inventory(null).catch(() => null),
    directAppsAPI.list().catch(() => []),
  ]);
  const servers = new Map<string, KitItem>();
  for (const engine of mcp?.engines ?? [])
    for (const entry of engine.config.entries) {
      if (!entry.enabled) continue;
      const known = servers.get(entry.name);
      if (known) known.engines.push(engine.id);
      else servers.set(entry.name, { id: entry.name, name: entry.name, engines: [engine.id] });
    }
  return {
    skills: (skills?.skills ?? []).map((row) => ({
      id: row.registryId || row.id.toLowerCase(),
      name: row.name,
      engines: [...row.targets],
    })),
    plugins: installs
      .filter((record) => record.kind === "plugins")
      .map((record) => ({
        id: record.id,
        name: record.name,
        engines: record.placed.map((placed) => placed.engine),
      })),
    mcp_servers: [...servers.values()],
    connectors: apps.map((app) => ({ id: app.app, name: app.name, engines: [] })),
  };
}

let computer: Promise<ComputerKit> | null = null;
const listeners = new Set<() => void>();

export function computerKit(fresh = false): Promise<ComputerKit> {
  if (fresh || !computer) {
    computer = readComputerKit().catch(() => emptyComputer());
    void computer.then(() => listeners.forEach((listener) => listener()));
  }
  return computer;
}

export function useComputerKit(): ComputerKit | null {
  const [kit, setKit] = useState<ComputerKit | null>(null);
  useEffect(() => {
    let live = true;
    const read = () => void computerKit().then((value) => live && setKit(value));
    read();
    listeners.add(read);
    return () => {
      live = false;
      listeners.delete(read);
    };
  }, []);
  return kit;
}

const engineless: KitKind[] = ["connectors"];

export interface MissingKitItem {
  kind: KitKind;
  id: string;
}

export function missingKit(kit: AgentKit, engine: string, here: ComputerKit): MissingKitItem[] {
  const missing: MissingKitItem[] = [];
  for (const kind of kitKinds)
    for (const id of kit[kind]) {
      const found = here[kind].find((item) => item.id === id);
      const placed =
        Boolean(found) &&
        (engineless.includes(kind) || !engine || Boolean(found?.engines.includes(engine)));
      if (!placed) missing.push({ kind, id });
    }
  return missing;
}

export function useMissingKit(kit: AgentKit, engine: string) {
  const here = useComputerKit();
  return useMemo(() => (here ? missingKit(kit, engine, here) : null), [here, kit, engine]);
}

export function kitItemName(kind: KitKind, id: string, here: ComputerKit | null) {
  const found = here?.[kind].find((item) => item.id === id);
  if (found) return found.name;
  const tail = id.split(/[/:]/).filter(Boolean).pop();
  return tail || id;
}

export function missingKitLine(missing: MissingKitItem[], here: ComputerKit | null): string {
  if (!missing.length) return "";
  const names = missing.map((item) => kitItemName(item.kind, item.id, here));
  return names.length === 1
    ? `Needs ${names[0]} on this computer`
    : `Needs ${names.slice(0, -1).join(", ")} and ${names.at(-1)} on this computer`;
}
