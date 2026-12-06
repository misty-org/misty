import type * as z from "zod/mini";
import type { AgentProfileInputSchema, AgentProfileSchema } from "./native_agents_schema";

export type AgentProfileInput = z.output<typeof AgentProfileInputSchema>;

export type AgentProfile = z.output<typeof AgentProfileSchema>;

export const agentDefinitionKeys = [
  "name",
  "role",
  "description",
  "instructions",
  "icon",
  "avatar",
  "engine",
  "engine_model",
  "reasoning_effort",
  "origin",
  "skills",
  "plugins",
  "mcp_servers",
  "connectors",
  "project_id",
] as const satisfies readonly (keyof AgentProfileInput)[];

export type AgentDefinition = Pick<AgentProfileInput, (typeof agentDefinitionKeys)[number]>;
