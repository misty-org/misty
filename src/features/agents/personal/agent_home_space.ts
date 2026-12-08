import type { AgentProfile } from "@/shared/schemas";

export const homeSpaceOf = (agent: Pick<AgentProfile, "space_id"> | null | undefined) =>
  agent?.space_id ?? "";
