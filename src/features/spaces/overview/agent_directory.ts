import { useCallback, useEffect, useState } from "react";
import { apiRequest, assertStableAPISession, readAPISessionGeneration } from "@/api/client";
import { readDeviceHeaders } from "@/api/client/device_headers";
import { onRealtimeConnection, onRealtimeMessage } from "@/api/realtime/realtime_extras";
import { spaceAgentsAPI, spaceAgentsChangedEvent, type SpaceAgent } from "@/features/agents";
import { useWorkspaceViewShown } from "@/features/app-windows";
import { ENGINE_NAMES, type EngineId } from "@/features/engine-config/channels";
import { hubAPI } from "@/features/spaces/agent_workspace/hub_api";
import { hubInstructions } from "@/features/spaces/agent_workspace/hub_channel";
import { setSpaceHub } from "@/features/spaces/agent_workspace/hub_resources";
import { spaceRequest } from "@/features/spaces/api/api";

interface PersonalAgent {
  agent_id: string;
  agent_name: string;
  portrait: string;
  instructions: string;
  engine_id: string;
  revision: number;
  can_run: boolean;
}

export type DirectoryAgent = PersonalAgent | SpaceAgent;

export interface AgentDraft {
  name: string;
  description: string;
  instructions: string;
  engine_id: string;
  mcp_servers: string[];
  connectors: string[];
  skills: string[];
}

export function draftOf(agent?: DirectoryAgent): AgentDraft {
  const shared = agent && "space_id" in agent ? agent : undefined;
  return {
    name: agent?.agent_name ?? "",
    description: shared?.description ?? "",
    instructions: agent?.instructions ?? "",
    engine_id: agent?.engine_id ?? "claude",
    mcp_servers: shared?.mcp_servers ?? [],
    connectors: shared?.connectors ?? [],
    skills: shared?.skills ?? [],
  };
}

export const engineLabel = (id: string) => ENGINE_NAMES[id as EngineId] || id || "Default";

export async function personalRequest<T>(path: string, init: RequestInit = {}) {
  const generation = readAPISessionGeneration();
  const headers = await readDeviceHeaders();
  assertStableAPISession(generation);
  const result = await apiRequest<T>(path, { ...init, headers, cache: "no-store" });
  assertStableAPISession(generation);
  return result;
}

async function listAgents(spaceId: string | undefined, signal: AbortSignal) {
  if (!spaceId) {
    const { agents } = await personalRequest<{ agents: PersonalAgent[] }>("/personal/agents", {
      signal,
    });
    if (!Array.isArray(agents)) throw new Error("Invalid agent list");
    return agents;
  }
  const { agents } = await spaceAgentsAPI.list(spaceId, signal);
  const unique = new Map<string, SpaceAgent>();
  for (const row of agents) {
    if (row.space_id !== spaceId) continue;
    const saved = unique.get(row.agent_id);
    if (!saved || row.revision > saved.revision) unique.set(row.agent_id, row);
  }
  const hasMain = [...unique.values()].some((row) => row.main);
  const deduped = hasMain
    ? [...unique.values()].filter(
        (row) =>
          row.main ||
          (row.agent_id !== "orchestrator" &&
            row.origin !== "orchestrator" &&
            row.description !== "Master orchestrator for this Space"),
      )
    : [...unique.values()];
  return deduped.sort(
    (a, b) => Number(!!b.main) - Number(!!a.main) || a.agent_name.localeCompare(b.agent_name),
  );
}

export async function saveDefinition(
  spaceId: string | undefined,
  agent: DirectoryAgent | undefined,
  draft: AgentDraft,
) {
  const name = draft.name.trim();
  if (!spaceId) {
    return personalRequest<PersonalAgent>(
      agent ? "/personal/agents/" + encodeURIComponent(agent.agent_id) : "/personal/agents",
      {
        method: agent ? "PUT" : "POST",
        body: JSON.stringify({
          name,
          portrait: agent && "portrait" in agent ? agent.portrait : "",
          engine_id: draft.engine_id,
          instructions: draft.instructions,
          revision: agent?.revision ?? 0,
        }),
      },
    );
  }
  const original = agent && "space_id" in agent ? agent : undefined;
  let instructions = draft.instructions;
  if (original?.main) {
    const hub = await hubAPI.get(spaceId);
    if (hub.agent_id !== original.agent_id) throw new Error("This Space’s main agent has changed.");
    if (
      hub.name !== original.agent_name ||
      (hub.instructions ?? "") !== original.instructions ||
      JSON.stringify(hub.skills ?? []) !== JSON.stringify(original.skills)
    ) {
      setSpaceHub(spaceId, hub);
      throw new Error("The main agent changed elsewhere. Cancel to see the latest configuration.");
    }
    const { memories } = await hubAPI.listMemories(spaceId);
    const next =
      hub.name !== name ||
      draft.instructions !== hub.instructions ||
      JSON.stringify(draft.skills) !== JSON.stringify(hub.skills ?? [])
        ? await hubAPI.update(spaceId, { name, instructions, skills: draft.skills })
        : hub;
    setSpaceHub(spaceId, next);
    instructions = hubInstructions(next, memories ?? []);
  }
  return spaceAgentsAPI.put(spaceId, original?.agent_id ?? "agent_" + crypto.randomUUID(), {
    ...draft,
    name,
    instructions,
    role: original?.role ?? "",
    project_id: original?.project_id,
    icon: original?.icon ?? "",
    avatar: original?.avatar ?? {},
    engine_model: original?.engine_model ?? "",
    reasoning_effort: original?.reasoning_effort ?? "",
    origin: original?.origin ?? "",
    revision: original?.revision ?? 0,
    plugins: original?.plugins ?? [],
  });
}

export async function changeAccess(agent: SpaceAgent, visibility: SpaceAgent["visibility"]) {
  await spaceRequest(
    "/spaces/" +
      encodeURIComponent(agent.space_id) +
      "/items/agent/" +
      encodeURIComponent(agent.agent_id) +
      "/visibility",
    {
      method: "PUT",
      body: JSON.stringify({ visibility }),
    },
  );
  return { ...agent, visibility, revision: agent.revision + 1 };
}

export function useAgentDirectory(spaceId?: string) {
  const [agents, setAgents] = useState<DirectoryAgent[]>();
  const [failed, setFailed] = useState(false);
  const [revision, setRevision] = useState(0);
  const reload = useCallback(() => setRevision((n) => n + 1), []);
  const shown = useWorkspaceViewShown();
  useEffect(() => {
    if (!shown) return;
    const changed = (event: Event) => {
      if (spaceId && (event as CustomEvent).detail?.spaceId === spaceId) reload();
    };
    const off = onRealtimeMessage("control", (event) => {
      if (!spaceId && event.action === "personal_agent.changed") reload();
    });
    const reconnect = onRealtimeConnection((id) => {
      if (id) reload();
    });
    window.addEventListener(spaceAgentsChangedEvent, changed);
    return () => {
      off();
      reconnect();
      window.removeEventListener(spaceAgentsChangedEvent, changed);
    };
  }, [shown, spaceId, reload]);

  useEffect(() => {
    if (!shown) return;
    const controller = new AbortController();
    setFailed(false);
    void listAgents(spaceId, controller.signal).then(
      (rows) => {
        if (!controller.signal.aborted) setAgents(rows);
      },
      () => {
        if (!controller.signal.aborted) {
          setAgents(undefined);
          setFailed(true);
        }
      },
    );
    return () => controller.abort();
  }, [spaceId, revision, shown]);

  function saved(row: DirectoryAgent) {
    setAgents((rows) => {
      if (!rows?.some((item) => item.agent_id === row.agent_id)) return [row, ...(rows ?? [])];
      return rows.map((item) =>
        item.agent_id === row.agent_id && item.revision <= row.revision ? row : item,
      );
    });
    if (spaceId)
      window.dispatchEvent(new CustomEvent(spaceAgentsChangedEvent, { detail: { spaceId } }));
    else reload();
  }
  return { agents, failed, reload, saved };
}
