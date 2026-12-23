import type * as z from "zod/mini";
import type { AgentProfileSchema } from "./native_agents_schema";

export type AgentProfile = z.output<typeof AgentProfileSchema>;
