import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useEnginesList, type InstalledTerminalAgent } from "@features/agents";
import { hasChat } from "@misty/agent-kit/engines/engineNames";
import { hostLabel } from "@features/agents/remote-projects";
import { parseRemoteFolder } from "@misty/core/project/remoteFolder";
import { useAgentsOn } from "./elsewhere/agentsElsewhere";
import { availableExtraAgents, workspaceAgents } from "./workspaceAgentCatalog";

export function useWorkspaceAgentLauncher(
  account: string,
  scope: string,
  workspaceId: string,
  folder: string | undefined,
  /** The linked folder before it was opened. It already tells which computer the agents are on. */
  linked = folder,
) {
  const engines = useEnginesList();
  const hostId = parseRemoteFolder(folder ?? linked)?.hostId;
  const there = useAgentsOn(hostId);
  const { refresh } = there;
  const [extras, setExtras] = useState<InstalledTerminalAgent[]>([]);
  const generation = useRef(0);
  useLayoutEffect(() => {
    const owner = generation;
    setExtras([]);
    return () => {
      owner.current++;
    };
  }, [account, scope, workspaceId, folder]);

  const discover = useCallback(
    (open: boolean) => {
      if (!open || !folder || !scope) return;
      if (hostId) return refresh();
      const owner = generation.current;
      void availableExtraAgents(scope).then((found) => {
        if (owner !== generation.current) return;
        setExtras(found);
      });
    },
    [folder, hostId, refresh, scope],
  );

  const options = useMemo(
    () =>
      hostId
        ? (there.agents ?? [])
            .filter((agent) => hasChat(agent.id))
            .map((agent) => ({ value: agent.id, label: agent.name }))
        : workspaceAgents(engines.data, extras)
            .filter((item) => item.installed && !item.unavailable)
            .map((item) => ({ value: item.id, label: item.name })),
    [engines.data, extras, hostId, there.agents],
  );

  return {
    options,
    discover,
    loading: hostId ? !there.agents && !there.error : engines.loading,
    /** The other computer the agents are on, and why it can't say which ones it has. */
    elsewhere: hostId
      ? { hostId, name: hostLabel(hostId), problem: there.agents ? undefined : there.error }
      : undefined,
  };
}
