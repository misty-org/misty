import type * as z from "zod/mini";
import type { AgentProfileSchema } from "./nativeAgentsSchema";

export type AgentProfile = z.output<typeof AgentProfileSchema>;
