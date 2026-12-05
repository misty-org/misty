import { useRef, type RefObject } from "react";
import { usePointerDrag, usePointerDropTarget } from "@misty/ui";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { activeCallAgents } from "./active_call";

export const callAgentScope = "call-agent";

export function useAgentCallDrag(agentId: string, name: string) {
  return usePointerDrag({ id: agentId, label: name, scope: callAgentScope });
}

export function useCallAgentDrop(ref: RefObject<HTMLElement | null>) {
  const live = useRef(activeCallAgents);
  usePointerDropTarget(ref, {
    scope: callAgentScope,
    hit: (x, y) => {
      const element = ref.current;
      if (!element || !live.current()) return null;
      const rect = element.getBoundingClientRect();
      const inside = x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom;
      return inside
        ? { id: "call", after: false, rect, axis: "y", box: true, label: "Bring into the call" }
        : null;
    },
    drop: (drag) => {
      const call = live.current();
      const agent = usePersonalAgentsStore.getState().agents.find((item) => item.id === drag.id);
      if (call && agent && !call.has(agent.id)) call.bring(agent);
    },
  });
}
