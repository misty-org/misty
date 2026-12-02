import { createDeviceSetting } from "@/shared/lib/device_setting";

export const useOpenAgentThreads = createDeviceSetting<string[]>({
  scope: "sidebar-open-agent-threads",
  defaults: [],
  normalize: (stored) =>
    Array.isArray(stored) ? stored.filter((id): id is string => typeof id === "string") : [],
});

export function openAgentThreads(agentId: string) {
  const setting = useOpenAgentThreads.getState();
  if (setting.value.includes(agentId)) return;
  setting.set((ids) => (ids.includes(agentId) ? ids : [...ids, agentId]));
}

export function foldAgentThreads(agentId: string) {
  const setting = useOpenAgentThreads.getState();
  if (!setting.value.includes(agentId)) return;
  setting.set((ids) => ids.filter((id) => id !== agentId));
}
