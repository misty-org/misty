// The agents on another computer, and what they can be asked for. That computer says so itself.
import { useCallback, useEffect } from "react";
import { create } from "zustand";
import { accountResets } from "@/features/account";
import type { TerminalAgentId } from "@/features/agents";
import { askHost, onHostBack, reachHost } from "@/features/remote-projects";
import type { EngineModel } from "@misty/work/engines/engine_models";
import { mistyModes, mistyModesOf, type EngineModeOption } from "@misty/work/engines/engine_modes";
import { failureText } from "@/desktop/shell/DesktopLayout/build-page/worktrees";

export interface AgentElsewhere {
  id: TerminalAgentId;
  name: string;
  modes: EngineModeOption[];
  models: EngineModel[];
}

interface HostAgents {
  agents?: AgentElsewhere[];
  loading?: boolean;
  error?: string;
}

const useStore = create<Record<string, HostAgents>>(() => ({}));
const asking = new Map<string, Promise<AgentElsewhere[]>>();

accountResets.listen(() => {
  asking.clear();
  useStore.setState({}, true);
});

interface Told {
  providers: {
    id: string;
    runs?: boolean;
    name?: string;
    modes?: string[];
    models?: EngineModel[];
  }[];
}

const kinds = new Map(
  [...mistyModes, { id: "full-access", label: "", kind: "no_asking" as const }].map((mode) => [
    mode.id,
    mode,
  ]),
);

async function ask(hostId: string): Promise<AgentElsewhere[]> {
  await reachHost(hostId);
  const { providers } = await askHost<Told>(hostId, "providers.probe", { runs: true });
  return providers
    .filter((agent) => agent.runs)
    .map((agent) => ({
      id: agent.id as TerminalAgentId,
      name: agent.name ?? agent.id,
      modes: mistyModesOf((agent.modes ?? []).flatMap((id) => kinds.get(id) ?? [])),
      models: agent.models ?? [],
    }));
}

/** Asks a computer which agents it has. What it said before stays in sight until it answers. */
export function readAgentsOn(hostId: string): Promise<AgentElsewhere[]> {
  const already = asking.get(hostId);
  if (already) return already;
  const set = (next: HostAgents) =>
    useStore.setState((all) => ({ [hostId]: { ...all[hostId], error: undefined, ...next } }));
  set({ loading: true });
  const work: Promise<AgentElsewhere[]> = ask(hostId)
    .then(
      (agents) => {
        if (asking.get(hostId) === work) set({ agents, loading: false });
        return agents;
      },
      (error: unknown) => {
        if (asking.get(hostId) === work) set({ loading: false, error: failureText(error) });
        throw error;
      },
    )
    .finally(() => {
      if (asking.get(hostId) === work) asking.delete(hostId);
    });
  asking.set(hostId, work);
  return work;
}

/** What one agent there can be asked for. It is only asked when that isn't known yet. */
export async function agentOn(hostId: string, engine: string) {
  const agents = useStore.getState()[hostId]?.agents ?? (await readAgentsOn(hostId));
  return agents.find((agent) => agent.id === engine);
}

const none: HostAgents = {};

/** The agents on another computer. Without one, this does nothing. */
export function useAgentsOn(hostId: string | undefined): HostAgents & { refresh(): void } {
  const told = useStore((all) => (hostId ? all[hostId] : undefined)) ?? none;
  const refresh = useCallback(() => {
    if (hostId) void readAgentsOn(hostId).catch(() => undefined);
  }, [hostId]);
  useEffect(() => {
    if (!hostId) return;
    if (!useStore.getState()[hostId]?.agents) refresh();
    return onHostBack((back) => {
      if (back === hostId) refresh();
    });
  }, [hostId, refresh]);
  return { ...told, refresh };
}
