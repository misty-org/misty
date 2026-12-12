import { useCallback } from "react";
import {
  kitOf,
  missingKit,
  missingKitLine,
  useComputerKit,
  useEnginesList,
  usePersonalAgentsStore,
} from "@/features/agents";

export function useAgentsNotReady() {
  const agents = usePersonalAgentsStore((state) => state.agents);
  const engines = useEnginesList().data;
  const here = useComputerKit();
  return useCallback(
    (agentId: string) => {
      const agent = agents.find((item) => item.id === agentId);
      if (!agent) return "";
      const engine = engines?.find((item) => item.id === agent.engine);
      if (agent.engine && engine && !engine.installed) return `${engine.name} isn't installed here`;
      if (!here) return "";
      const missing = missingKit(kitOf(agent), agent.engine ?? "", here);
      return missingKitLine(missing, here);
    },
    [agents, engines, here],
  );
}
