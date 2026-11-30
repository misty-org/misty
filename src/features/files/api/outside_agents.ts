import { invoke } from "@/shared/platform/native_invoke";

export interface OutsideAgent {
  id: string;
  agentId: string;
  name: string;
  createdAt: number;
}

export interface MadeOutsideAgent {
  agent: OutsideAgent;
  token: string;
  url: string;
  config: string;
}

export const outsideAgentsApi = {
  list: () => invoke<[OutsideAgent[], string | null]>("outside_agents_list"),
  create: (name: string) => invoke<MadeOutsideAgent>("outside_agents_create", { name }),
  remove: (id: string) => invoke<void>("outside_agents_remove", { id }),
};
