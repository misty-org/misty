import type * as z from "zod/mini";
import { apiRequest } from "@/api/client";
import type { spaceAgentSchema } from "./space_agents_schema";

const schemas = () => import("./space_agents_schema");

export type SpaceAgent = z.output<typeof spaceAgentSchema>;

export interface SpaceAgentDefinition {
  project_id?: string;
  name: string;
  role: string;
  description: string;
  instructions: string;
  icon: string;
  avatar: Record<string, unknown>;
  engine_id: string;
  engine_model: string;
  reasoning_effort: string;
  origin: string;
  revision: number;
  skills: string[];
  plugins: string[];
  mcp_servers: string[];
  connectors: string[];
}

const spacePath = (spaceId: string, agentId = "") =>
  `/spaces/${encodeURIComponent(spaceId)}/agents${agentId ? `/${encodeURIComponent(agentId)}` : ""}`;

export const spaceAgentsAPI = {
  async list(spaceId: string, signal?: AbortSignal) {
    const [{ agentsSchema }, body] = await Promise.all([
      schemas(),
      apiRequest<unknown>(spacePath(spaceId), { signal }),
    ]);
    return agentsSchema.parse(body);
  },
  async mine(signal?: AbortSignal) {
    const [{ agentsSchema }, body] = await Promise.all([
      schemas(),
      apiRequest<unknown>("/me/space-agents", { signal }),
    ]);
    return agentsSchema.parse(body);
  },
  async put(spaceId: string, agentId: string, definition: SpaceAgentDefinition) {
    const [{ spaceAgentSchema: schema }, body] = await Promise.all([
      schemas(),
      apiRequest<unknown>(spacePath(spaceId, agentId), {
        method: "PUT",
        body: JSON.stringify(definition),
      }),
    ]);
    return schema.parse(body);
  },
  async remove(spaceId: string, agentId: string) {
    await apiRequest<unknown>(spacePath(spaceId, agentId), { method: "DELETE" });
  },
  async setWake(spaceId: string, agentId: string, allow: boolean) {
    await apiRequest<unknown>(`${spacePath(spaceId, agentId)}/wake`, {
      method: "PUT",
      body: JSON.stringify({ allow }),
    });
  },
};
