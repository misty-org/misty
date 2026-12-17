// T3 Code WelcomePage.tsx (3230a8a3) keeps successful work across retries.
// MIT, Copyright (c) 2026 T3 Tools Inc., see NOTICE.
import { isAPISessionTransitioning, readAPISessionGeneration } from "@/api/client/session";
import { agentAccountId, usePersonalAgentsStore } from "@/features/agents";
import { currentProfile, currentWindowId, spaceWindow } from "@/features/app-windows";
import { ENGINE_NAMES, type EngineId } from "@/features/engine-config/channels";
import { disk } from "@/features/files";

export function setupOwner() {
  return JSON.stringify([
    agentAccountId(),
    readAPISessionGeneration(),
    currentProfile().id,
    currentWindowId(),
    spaceWindow().key,
  ]);
}

export function setupAgents(ready: readonly EngineId[], createdSpace: string) {
  const account = agentAccountId();
  const store = usePersonalAgentsStore.getState();
  if (
    !account ||
    store.accountId !== account ||
    store.loading ||
    store.error ||
    isAPISessionTransitioning()
  )
    return [];
  const space = spaceWindow().spaceId ?? createdSpace;
  return ready.flatMap((engine) => {
    const matched = store.agents.find(
      (agent) =>
        agent.enabled &&
        agent.engine === engine &&
        !!agent.id &&
        !!agent.name?.trim() &&
        (!agent.owner_user_id || agent.owner_user_id === account) &&
        (!agent.space_id || agent.space_id === space),
    );
    if (!matched || store.agents.filter((agent) => agent.id === matched.id).length !== 1) return [];
    return [
      {
        id: matched.id,
        name: matched.name,
        engine: ENGINE_NAMES[engine] ?? engine,
        identity: JSON.stringify([
          matched.id,
          matched.owner_user_id,
          matched.space_id,
          matched.version,
          matched.revision,
          matched.name,
          engine,
        ]),
      },
    ];
  });
}

export type SetupRecipient = ReturnType<typeof setupAgents>[number];
export type FolderApproval = { agent: SetupRecipient; path: string; writes: boolean };

// Check before every call. A response may have been lost after a successful
// grant. Native creation also updates the access mode of existing grants.
export async function giveSelectedFolders(
  requests: readonly FolderApproval[],
  current: () => boolean,
  recipients: () => SetupRecipient[],
) {
  const failed: FolderApproval[] = [];
  for (const request of requests) {
    const { agent, path, writes } = request;
    const eligible = () => current() && recipients().some((a) => a.identity === agent.identity);
    if (!current()) break;
    if (!eligible()) {
      failed.push(request);
      continue;
    }
    try {
      const held = await disk.folderGrants(agent.id);
      if (!eligible()) {
        failed.push(request);
        continue;
      }
      if (
        held.some(
          (grant) =>
            grant.agentId === agent.id &&
            grant.root === path &&
            grant.revokedAt === null &&
            (grant.caps === "read_write" || (!writes && grant.caps === "read")),
        )
      )
        continue;
      const saved = await disk.giveFolder({ agentId: agent.id, path, writes });
      if (
        saved.root !== path ||
        saved.agentId !== agent.id ||
        saved.revokedAt !== null ||
        saved.caps !== (writes ? "read_write" : "read")
      )
        failed.push(request);
    } catch {
      failed.push(request);
    }
  }
  return failed;
}
